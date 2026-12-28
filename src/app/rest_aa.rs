//! **2x antialiasing at rest** (docs/archive/projects/flame-3d-next.md, §1): a
//! flame at rest renders again at twice the viewport's size a side and is
//! scaled down, as the PNG export's 2x Antialiasing is: twice the size,
//! four times the iterations, the firefly clamp
//! (`renderer::upscale::Upscale::run_down`).
//!
//! A change of size starts the picture again, so it is for a picture at
//! rest only. An edit, a drag or playback goes back to the plain size at
//! once, and the doubled picture begins `REST` after the last of them. Until
//! it has as many samples as the plain one had, the plain one stays on
//! screen: with fewer, the change would show as noise.
//!
//! What counts as an edit is said (`edited`), not read off the iteration
//! count: a shadow map refitted or a deep-zoom plan arriving starts the
//! picture again too, and going back for those would never end.

use web_time::{Duration, Instant};

/// How long a picture is left alone before it is doubled.
const REST: Duration = Duration::from_millis(700);

/// How often the doubled picture is lit, tone-mapped and scaled down while
/// it gathers samples. A lit solid's takes some 50 ms at that size on a GTX
/// 1660 SUPER; each frame, it left the governor no time for samples.
const EVERY: Duration = Duration::from_millis(400);

/// What the doubled picture's iteration limit is, in the plain one's: as
/// many samples a pixel (`export::supersample`).
const ITERATIONS: u64 = 4;

#[derive(Debug, Default)]
pub(crate) struct RestAa {
    last_edit: Option<Instant>,
    doubled: bool,
    /// The plain picture's iterations when it was doubled: it is shown
    /// until the doubled one has as many.
    hold: Option<u64>,
    /// When the doubled picture was last drawn, and its iterations then.
    drawn: Option<(Instant, u64)>,
    /// Frames the last doubled picture still stands for, back at the plain
    /// size: a solid's first dispatch finds depths and plots nothing, and
    /// showed as a black frame at the start of every edit.
    leaving: u32,
}

impl RestAa {
    /// The user changed what the picture is: back to the plain size.
    pub(super) fn edited(&mut self, now: Instant) {
        self.last_edit = Some(now);
        self.leave();
    }

    fn leave(&mut self) {
        if self.doubled {
            self.leaving = 2;
        }
        self.doubled = false;
        self.hold = None;
        self.drawn = None;
    }

    /// Each frame, before the picture's size is asked for. `wanted`: the
    /// setting is on, for a flame that is not playing, on a device with
    /// room. `iterations`: the plain picture's so far, `None` while it is
    /// not to be doubled (paused). True when it is doubled this frame, and
    /// the picture on screen is to be kept.
    pub(super) fn step(&mut self, wanted: bool, iterations: Option<u64>, now: Instant) -> bool {
        if !wanted {
            self.leave();
            return false;
        }
        match iterations {
            Some(n) if n > 0 && !self.doubled && self.rested(now) => {
                self.doubled = true;
                self.leaving = 0;
                self.hold = Some(n);
                true
            }
            _ => false,
        }
    }

    fn rested(&self, now: Instant) -> bool {
        self.last_edit.is_none_or(|t| now.duration_since(t) >= REST)
    }

    pub(super) fn doubled(&self) -> bool {
        self.doubled
    }

    /// Whether the upscale pass's output is what to show, though the
    /// picture may be the viewport's size.
    pub(super) fn kept(&self) -> bool {
        self.doubled || self.leaving > 0
    }

    /// The iterations the picture stops at, of a config's `max`.
    pub(super) fn target(&self, max: u64) -> u64 {
        if self.doubled { max.saturating_mul(ITERATIONS) } else { max }
    }

    /// Whether the kept picture is still the one to show, the renderer's
    /// having `iterations`; `resized`, whether it renders doubled yet.
    pub(super) fn holding(&mut self, iterations: u64, resized: bool) -> bool {
        if resized && self.hold.is_some_and(|n| iterations >= n) {
            self.hold = None;
        }
        self.hold.is_some()
    }

    /// Whether this frame draws the picture (lights it, tone-maps it,
    /// scales it down): each, but a doubled one that is `resized` and has
    /// nothing new to show. `last`, whether it has all its iterations.
    pub(super) fn draws(&mut self, iterations: u64, resized: bool, last: bool, now: Instant) -> bool {
        if self.holding(iterations, resized) {
            return false;
        }
        if self.leaving > 0 {
            self.leaving -= 1;
            return self.leaving == 0;
        }
        if !self.doubled || !resized {
            return true;
        }
        let due = self.drawn.is_none_or(|(at, n)| n != iterations && (last || now.duration_since(at) >= EVERY));
        if due {
            self.drawn = Some((now, iterations));
        }
        due
    }

    /// The light or the tone map changed: draw the doubled picture on this
    /// frame, whatever it has -- the kept one has the old settings.
    pub(super) fn show_now(&mut self) {
        self.hold = None;
        self.drawn = None;
    }
}

impl super::App {
    /// Whether the viewport's picture is one to double at rest.
    pub(super) fn rest_aa_wanted(&self) -> bool {
        use crate::scene::transforms::RenderMode;
        let config = self.config_manager.active_config();
        if !self.flame_antialiasing()
            || !matches!(config.render_mode, RenderMode::TwoD | RenderMode::ThreeD)
            || self.animation_controller.is_playing()
            || self.fractal_viewport_size == (0, 0)
        {
            return false;
        }
        let (w, h) = self.full_render_size(self.fractal_viewport_size);
        let limits = self.gpu.device.limits();
        w.max(h).saturating_mul(2) <= limits.max_texture_dimension_2d
            && crate::gpu::buffers::FlameBuffers::has_room(&limits, w * 2, h * 2, config.render_mode == RenderMode::ThreeD)
    }

    /// Whether the picture is waiting out its rest, so that the event loop
    /// is not to sleep before it is doubled.
    pub(super) fn rest_aa_due(&self) -> bool {
        !self.paused && !self.viewport_was_held && !self.rest_aa.doubled() && self.rest_aa_wanted()
    }

    /// The doubling's step for this frame, and the picture on screen kept
    /// when it is doubled (in the upscale pass's output, which shows it).
    pub(super) fn step_rest_aa(&mut self) {
        // A frozen viewport keeps its last picture, and so its size.
        let exporting = self.export_status.lock().map(|s| s.active).unwrap_or(false);
        if exporting || self.viewport_frozen || self.viewport_was_held {
            return;
        }
        let wanted = self.rest_aa_wanted();
        let now = Instant::now();
        if self.should_use_overwrite() {
            self.rest_aa.edited(now);
        }
        let iterations = self.flame_renderer.as_ref().filter(|_| !self.paused).map(|r| r.total_iterations());
        if !self.rest_aa.step(wanted, iterations, now) {
            return;
        }
        let display = self.display_size();
        let Some(renderer) = self.flame_renderer.as_ref() else { return };
        let size = (renderer.width, renderer.height);
        // Drawn up already, below the display's size: that is the picture.
        if super::render_scale::upscales(size, display) && self.upscale.output().is_some() {
            return;
        }
        let effects = self.config_manager.active_config().color_effects.iter().any(|e| e.enabled);
        let shown = if effects { self.effect_chain.get_color_output() } else { None }
            .unwrap_or_else(|| renderer.get_fractal_texture_view());
        let mut encoder = self.gpu.device.create_command_encoder(&egui_wgpu::wgpu::CommandEncoderDescriptor {
            label: Some("Keep Plain Picture"),
        });
        self.upscale.run(
            &self.gpu.device,
            &self.gpu.queue,
            &mut encoder,
            shown,
            size,
            display,
            crate::renderer::upscale::UpscaleFilter::Bilinear,
        );
        self.gpu.queue.submit(std::iter::once(encoder.finish()));
        if let Some((view, (w, h))) = self.upscale.output() {
            self.egui_layer.register_fractal_texture(&self.gpu.device, view, w, h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_doubles_once_left_alone_and_goes_back_at_an_edit() {
        let t0 = Instant::now();
        let mut aa = RestAa::default();
        aa.edited(t0);
        assert!(!aa.step(true, Some(1000), t0 + REST / 2), "too soon");
        assert!(!aa.step(true, Some(0), t0 + REST), "nothing drawn yet");
        assert!(!aa.step(true, None, t0 + REST), "paused");
        assert!(aa.step(true, Some(1000), t0 + REST));
        assert!(aa.doubled());
        assert_eq!(aa.target(300), 1200);
        assert!(!aa.step(true, Some(0), t0 + REST * 2), "once");
        assert!(aa.doubled(), "its own restart is no edit");
        aa.edited(t0 + REST * 3);
        assert!(!aa.doubled());
        assert!(!aa.draws(5, false, false, t0) && aa.kept(), "a frame's grace");
        assert!(aa.draws(5, false, false, t0) && !aa.kept());
        assert_eq!(aa.target(300), 300);
        assert!(!aa.holding(0, true));
    }

    #[test]
    fn the_plain_picture_shows_until_the_doubled_one_has_as_much() {
        let t0 = Instant::now();
        let mut aa = RestAa::default();
        assert!(aa.step(true, Some(1000), t0));
        assert!(aa.holding(1000, false), "still the plain renderer's count");
        assert!(aa.holding(0, true));
        assert!(aa.holding(999, true));
        assert!(!aa.holding(1000, true));
        assert!(!aa.holding(0, true), "a restart does not bring it back");
        aa.step(false, Some(1000), t0);
        assert!(!aa.doubled(), "off, or playing");
        assert!(aa.step(true, Some(5), t0));
        aa.show_now();
        assert!(!aa.holding(0, true));
        assert!(aa.doubled());
    }

    #[test]
    fn the_doubled_picture_is_drawn_a_few_times_a_second() {
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        let mut aa = RestAa::default();
        assert!(aa.draws(5, true, false, t0), "a plain one, always");
        assert!(aa.step(true, Some(100), t0));
        assert!(!aa.draws(50, true, false, t0), "the plain one shows");
        assert!(aa.draws(100, true, false, t0 + ms(10)));
        assert!(!aa.draws(120, true, false, t0 + ms(20)));
        assert!(aa.draws(140, true, false, t0 + ms(10) + EVERY));
        assert!(!aa.draws(150, true, false, t0 + ms(20) + EVERY));
        aa.show_now();
        assert!(aa.draws(150, true, false, t0 + ms(30) + EVERY), "a tone edit shows at once");
        assert!(aa.draws(400, true, true, t0 + ms(40) + EVERY), "and the last");
        assert!(!aa.draws(400, true, true, t0 + EVERY * 9), "once");
    }
}
