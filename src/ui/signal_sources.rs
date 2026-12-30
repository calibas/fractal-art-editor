//! **A signal track's sources**, as the track editor shows them
//! (docs/archive/projects/signals-in-tracks.md): what the Signals panel held --
//! the audio file and its analysis, live capture, `.signal` files, the
//! values at the playhead -- for the source a track reads, and the
//! soundtrack's row in the Animation panel.

use crate::audio::{AudioCapture, AudioManager, AudioPlayer, CaptureState, PlaybackState};

/// What the sources keep between frames: the capture devices, a BPM set
/// over the detected one, the `.signal` files loaded.
#[derive(Default)]
pub struct SignalSourcesState {
    /// The OSC settings being edited: a port or address takes effect
    /// when its field is left, not at each keystroke.
    pub osc_edit: Option<crate::signal::osc::OscSettings>,
    /// The device live capture uses, and the list it is chosen from.
    pub selected_device_index: usize,
    pub device_list: Vec<String>,
    /// A BPM set over the detected one (None: the detected one).
    pub user_bpm: Option<f32>,
    /// The names of the signals loaded from `.signal` files.
    pub loaded_signal_files: Vec<String>,
}

impl SignalSourcesState {
    /// The capture devices, again.
    pub fn refresh_device_list(&mut self) {
        self.device_list = AudioCapture::list_devices();
        if self.device_list.is_empty() {
            self.device_list.push("Default".to_string());
        }
    }
}

/// What the sources' controls reach: the audio, the capture, the signals,
/// and the requests the app answers (a file picker each).
pub struct SourcesContext<'a> {
    pub audio_manager: &'a mut AudioManager,
    pub audio_capture: &'a mut AudioCapture,
    pub signal_manager: &'a mut crate::signal::SignalManager,
    pub osc: &'a mut crate::signal::osc::OscInput,
    pub state: &'a mut SignalSourcesState,
    pub load_audio_file: &'a mut bool,
    pub load_signal_file: &'a mut bool,
    pub save_signal_file: &'a mut Option<String>,
}

/// A value from 0 to 1 as a bar and its number.
pub fn meter(ui: &mut egui::Ui, value: f32) {
    ui.add(egui::ProgressBar::new(value.clamp(0.0, 1.0)).desired_width(140.0).text(format!("{value:.2}")));
}

/// The audio file: what is loaded, Load, the analysis's progress.
pub fn audio_file(ui: &mut egui::Ui, audio_manager: &AudioManager, load_audio_file: &mut bool) {
    ui.horizontal(|ui| {
        ui.label(t!("audio.file_label"));
        if let Some(audio) = audio_manager.audio_data() {
            ui.label(format!("{:.1}s | {}Hz | {}ch", audio.duration(), audio.sample_rate, audio.channels));
        } else {
            ui.label(t!("audio.no_file_loaded"));
        }
        if ui.button(t!("audio.load_button")).on_hover_text(t!("audio.load_button_tip")).clicked() {
            *load_audio_file = true;
        }
    });
    if audio_manager.is_analyzing() {
        ui.add(egui::ProgressBar::new(audio_manager.analysis_progress()).text(t!("audio.analyzing")));
    }
}

/// The detected tempo and a BPM set over it, which lays `beat` and
/// `beat_phase` out again on a grid anchored at the first onset.
pub fn bpm_row(ui: &mut egui::Ui, audio_manager: &mut AudioManager, signal_manager: &mut crate::signal::SignalManager, state: &mut SignalSourcesState) {
    let Some(detected) = audio_manager.get_signal("bpm").and_then(|s| s.data.first().copied()) else { return };
    let mut changed: Option<f32> = None;
    ui.horizontal(|ui| {
        ui.label("BPM");
        let mut bpm = state.user_bpm.unwrap_or(detected);
        if ui.add(super::VkbDragValue::new(&mut bpm).range(30.0..=300.0).speed(0.1).fixed_decimals(1)).on_hover_text(t!("audio.bpm_tip")).changed() {
            state.user_bpm = Some(bpm);
            changed = Some(bpm);
        }
        if state.user_bpm.is_some() && ui.small_button("↺").on_hover_text(t!("audio.bpm_reset_tip")).clicked() {
            state.user_bpm = None;
            changed = Some(detected);
        }
    });
    if let Some(bpm) = changed {
        regenerate_beat_signals(audio_manager, bpm);
        signal_manager.import_from_producer(audio_manager);
    }
}

/// Live capture: the device, start and stop, the state, the level.
pub fn live_capture(ui: &mut egui::Ui, audio_capture: &mut AudioCapture, state: &mut SignalSourcesState) {
    if state.device_list.is_empty() {
        state.refresh_device_list();
    }
    ui.horizontal(|ui| {
        if ui.button(t!("audio.refresh_devices")).on_hover_text(t!("audio.refresh_devices_tip")).clicked() {
            state.refresh_device_list();
        }
        let current = state.device_list.get(state.selected_device_index).cloned().unwrap_or_else(|| "Default".to_string());
        egui::ComboBox::from_id_salt("live_capture_device").selected_text(current).show_ui(ui, |ui| {
            for (i, device) in state.device_list.iter().enumerate() {
                if ui.selectable_label(i == state.selected_device_index, device).clicked() {
                    state.selected_device_index = i;
                    // Switching while live switches: the selection alone
                    // changes nothing in the capture thread. If the new
                    // device will not open, capture stops, so the button
                    // says what is so.
                    if audio_capture.is_capturing() {
                        audio_capture.stop();
                        if let Err(e) = audio_capture.start_device(Some(device.as_str())) {
                            log::error!("Could not switch audio capture to '{device}': {e}");
                        }
                    }
                }
            }
        })
        .response
        .on_hover_text(t!("audio.device_tip"));
    });
    ui.horizontal(|ui| {
        let capture_state = audio_capture.state();
        let label = match capture_state {
            CaptureState::Capturing => t!("audio.stop_capture"),
            _ => t!("audio.start_capture"),
        };
        if ui.button(label.as_ref()).on_hover_text(t!("audio.capture_tip")).clicked() {
            if capture_state == CaptureState::Capturing {
                audio_capture.stop();
            } else {
                let device = state.device_list.get(state.selected_device_index).map(|s| s.as_str());
                if let Err(e) = audio_capture.start_device(device) {
                    log::error!("Failed to start capture: {e}");
                }
            }
        }
        let status = match capture_state {
            CaptureState::Capturing => t!("audio.capturing"),
            CaptureState::Stopped => t!("audio.stopped"),
            #[cfg(target_arch = "wasm32")]
            CaptureState::RequestingPermission => t!("audio.requesting_permission"),
            #[cfg(target_arch = "wasm32")]
            CaptureState::Error => t!("audio.capture_error"),
        };
        ui.label(status.as_ref());
    });
    #[cfg(target_arch = "wasm32")]
    if audio_capture.state() == CaptureState::Error {
        if let Some(msg) = audio_capture.error_message() {
            ui.colored_label(egui::Color32::from_rgb(255, 120, 120), t!(msg));
        }
    }
    if audio_capture.is_capturing() {
        let amplitude = audio_capture.amplitude();
        ui.horizontal(|ui| {
            ui.label(t!("audio.level"));
            ui.add(egui::ProgressBar::new(amplitude).desired_width(150.0));
            ui.label(format!("{:.0} dB", 20.0 * amplitude.max(0.001).log10()));
        });
    }
}

/// A transport's state, said.
fn link_label(ui: &mut egui::Ui, link: &crate::signal::osc::Link, udp: bool) {
    use crate::signal::osc::Link;
    match link {
        Link::Off => {
            ui.weak(t!("track_editor.osc_off"));
        }
        Link::Connecting => {
            ui.weak(t!("track_editor.osc_connecting"));
        }
        Link::Up(port) if udp => {
            ui.label(t!("track_editor.osc_listening", port = port));
        }
        Link::Up(_) => {
            ui.label(t!("track_editor.osc_connected"));
        }
        Link::Failed(e) => {
            ui.colored_label(egui::Color32::from_rgb(255, 120, 120), e);
        }
    }
}

/// **OSC's transports**: UDP (desktop) and a WebSocket bridge, each on or
/// off with its state. The machine's settings (`SystemSettings::osc`),
/// saved by the dock when they change.
pub fn osc_connection(ui: &mut egui::Ui, osc: &mut crate::signal::osc::OscInput, state: &mut SignalSourcesState) {
    let running = osc.settings().clone();
    let mut s = state.osc_edit.clone().unwrap_or_else(|| running.clone());
    let mut apply = false;
    #[cfg(not(target_arch = "wasm32"))]
    ui.horizontal(|ui| {
        apply |= ui.checkbox(&mut s.udp, t!("track_editor.osc_udp")).on_hover_text(t!("track_editor.osc_udp_tip")).changed();
        let port = ui.add(egui::DragValue::new(&mut s.udp_port).range(1..=65535).speed(0.0));
        apply |= port.lost_focus() || port.drag_stopped();
        apply |= ui
            .checkbox(&mut s.udp_any_host, t!("track_editor.osc_any_host"))
            .on_hover_text(t!("track_editor.osc_any_host_tip"))
            .changed();
        link_label(ui, &osc.udp_state(), true);
    });
    ui.horizontal(|ui| {
        apply |= ui.checkbox(&mut s.websocket, t!("track_editor.osc_websocket")).on_hover_text(t!("track_editor.osc_websocket_tip")).changed();
        let url = ui.add(egui::TextEdit::singleline(&mut s.websocket_url).desired_width(180.0));
        apply |= url.lost_focus();
        link_label(ui, &osc.websocket_state(), false);
    });
    if apply && s != running {
        osc.apply(&s);
    }
    state.osc_edit = if apply { None } else { Some(s) };
}

/// `.signal` files: Load (desktop), and for `selected`, Save and Remove.
/// Returns the name removed, if one was.
pub fn signal_files(ui: &mut egui::Ui, ctx: &mut SourcesContext, selected: &str) -> Option<String> {
    let mut removed = None;
    ui.horizontal(|ui| {
        // Greyed in the web app, where no picker reads a .signal yet
        // (BACKLOG.md).
        if ui
            .add_enabled(!cfg!(target_arch = "wasm32"), egui::Button::new(t!("signal.load_signal_file")))
            .on_hover_text(t!("signal.load_signal_file_tip"))
            .on_disabled_hover_text(t!("signal.files_not_on_web"))
            .clicked()
        {
            *ctx.load_signal_file = true;
        }
        if !selected.is_empty() && ctx.signal_manager.get(selected).is_some() {
            if ui.small_button(t!("signal.save_signal")).on_hover_text(t!("signal.save_signal_tip")).clicked() {
                *ctx.save_signal_file = Some(selected.to_string());
            }
            if ctx.state.loaded_signal_files.iter().any(|n| n == selected) && ui.small_button(t!("signal.remove_signal_file")).on_hover_text(t!("signal.remove_signal_file_tip")).clicked() {
                ctx.state.loaded_signal_files.retain(|n| n != selected);
                ctx.signal_manager.remove(selected);
                removed = Some(selected.to_string());
            }
        }
    });
    removed
}

/// **The soundtrack's row** in the Animation panel: its file, Load, and
/// playback (play or pause, stop, where it is) -- the player Sync audio
/// drives with the timeline.
pub fn soundtrack_row(ui: &mut egui::Ui, audio_manager: &AudioManager, audio_player: &mut AudioPlayer, name: Option<&str>, load_audio_file: &mut bool) {
    ui.horizontal_wrapped(|ui| {
        ui.label(t!("animation_panel.soundtrack"));
        match (name, audio_manager.duration()) {
            (Some(name), Some(d)) => ui.label(format!("{name} ({d:.1}s)")),
            (None, Some(d)) => ui.label(format!("({d:.1}s)")),
            (Some(name), None) => ui.weak(t!("animation_panel.soundtrack_not_loaded", name = name)),
            (None, None) => ui.weak(t!("audio.no_file_loaded")),
        };
        if ui.small_button(t!("audio.load_button")).on_hover_text(t!("audio.load_button_tip")).clicked() {
            *load_audio_file = true;
        }
        if let Some(duration) = audio_manager.duration() {
            let playing = audio_player.state() == PlaybackState::Playing;
            if ui.small_button(if playing { t!("audio.pause") } else { t!("audio.play") }.as_ref()).clicked() {
                if playing {
                    audio_player.pause();
                } else {
                    let _ = audio_player.play();
                }
            }
            if ui.small_button(t!("audio.stop")).clicked() {
                audio_player.stop();
            }
            let position = audio_player.position_seconds();
            ui.add(
                egui::ProgressBar::new((position / duration).clamp(0.0, 1.0) as f32)
                    .desired_width(120.0)
                    .text(format!("{position:.1}s")),
            );
        }
    });
}

/// `beat` and `beat_phase` laid out again at `bpm`, anchored at the first
/// onset: `beat_phase` a 0-to-1 ramp each beat, `beat` 1 where it wraps.
pub fn regenerate_beat_signals(audio_manager: &mut AudioManager, bpm: f32) {
    use crate::signal::{Signal, SignalType};
    let Some(onset) = audio_manager.get_signal("onset") else { return };
    let (onset_data, signal_rate) = (onset.data.clone(), onset.sample_rate);
    if bpm <= 0.0 {
        return;
    }
    let period = signal_rate * 60.0 / bpm as f64;
    let n = onset_data.len();
    let first_onset = onset_data.iter().position(|&v| v > 0.0).unwrap_or(0);
    let beat_phase: Vec<f32> = (0..n)
        .map(|i| (((i as f64 - first_onset as f64).rem_euclid(period) / period) as f32).clamp(0.0, 1.0))
        .collect();
    let mut beat = vec![0.0f32; n];
    for i in 1..n {
        if beat_phase[i] < beat_phase[i - 1] - 0.5 {
            beat[i] = 1.0;
        }
    }
    if beat_phase.first().is_some_and(|p| *p < 0.01) {
        beat[0] = 1.0;
    }
    audio_manager.insert_signal("bpm".to_string(), Signal::new("bpm".to_string(), 1.0, SignalType::Scalar, vec![bpm]));
    audio_manager.insert_signal("beat_phase".to_string(), Signal::new("beat_phase".to_string(), signal_rate, SignalType::Continuous, beat_phase));
    audio_manager.insert_signal("beat".to_string(), Signal::new("beat".to_string(), signal_rate, SignalType::Trigger, beat));
}
