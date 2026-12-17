# Signals in the track editor, and OSC

> **Archived 2026-12-17** -- finished: merged (PR #199), tried by the user in the desktop app and in Firefox and Chrome. Reference: [ANIMATION.md](../../main/ANIMATION.md) (*Track editor*, *Signal sources*, *OSC input*, *Recording*).

**Status 2026-12-17: DONE**, merged (PR #199): all six stages (section
10). The user tried it on the desktop and the web: OSC over WebSocket
works in Firefox and Chrome; Safari untried.

Asked by the user: "get rid of the Signals panel, but not any of the
functionality ... roll it all into the Add/Edit Track panel ... select
from an audio file, live capture, a signal file, or a waveform (sine,
triangle, sawtooth, square, noise)", and "Open Sound Control (OSC)
support for animations ... UDP/websockets for the desktop app, and
websockets for WASM. Note that websockets to localhost works differently
depending on the browser." (The two small Add Track changes asked with
it -- the section named "Scripts" without an icon, and New in the Rhai
Editor keeping the dialog open -- are on `main`, 88be6475.)

The reference for what exists is [ANIMATION.md](../../main/ANIMATION.md)
(*Signals*, *The Signals panel*, *Audio*). An earlier idea for OSC,
UDP only, is [osc-input.md](../experimental/osc-input.md); this plan
takes its listener and producer design and replaces it.

## 1. What the Signals panel does today, and where each part goes

| the panel's section | what it holds | where it goes |
|---|---|---|
| Audio File: load, playback (play, pause, stop, position) | one audio file, analysed into `amplitude`, `energy_low/mid/high`, `spectral_centroid`, `spectral_flux`, `onset`, `bpm`, `beat`, `beat_phase` | **the animation's soundtrack** (section 3): loaded from the track editor's Audio source or the Animation panel; playback beside Sync audio in the Animation panel |
| Live Capture: device, start/stop, level meter | the `live_*` signals | the track editor's **Live capture** source |
| Signal Generators: add, edit, delete | named generators (`gen_1`, ...), saved in `Animation::generators` | the track editor's **Waveform** source, **per track** (decision 1) |
| Signal Files: load, save, remove | `.signal` files' signals, by the name inside | the track editor's **Signal file** source |
| Signal Monitor, BPM override | the values at the playhead; a BPM that regenerates `beat`/`beat_phase` | a **value meter** under every source; the BPM override in the Audio source |

The panel itself goes: `PanelType::Signal`, its Window-menu row, its
place in the compact layout, `signal_panel.rs`. Layouts are not saved to
disk, so no stored layout names it.

## 2. A signal track's source

`TrackSource::Signal` keeps its mapping fields (min and max output,
smoothing, start and end, fades) and gains **`source: SignalSource`**:

| kind | holds | reads |
|---|---|---|
| `Waveform` | waveform, frequency, phase | its own signal, rendered at 100 Hz over the duration as a generator is today |
| `Audio` | the feature (`amplitude`, ...) | the soundtrack's analysis |
| `Live` | the feature (`live_amplitude`, ...) | the live capture producer |
| `File` | the signal's name | a loaded `.signal` |
| `Osc` | the address, an input range (min, max) | the OSC producer (section 4) |
| `Recorded` | the samples, their rate, what they were recorded from | its own data (section 5) |

On disk it is `"source": {"kind": "waveform", ...}` beside the track's
other fields. **Old files** have `signal_name` alone (and the animation
`generators`); on load each becomes a source: a generator's name ->
`Waveform` with that generator's settings (decision 1: every track that
read `gen_1` gets its own copy), an audio feature's name -> `Audio`, a
`live_*` name -> `Live`, anything else -> `File`. A file saved by this
version is read by an older one as a signal track whose `signal_name` it
cannot find (it is written, the source's name, so an older version shows
which); nothing is lost on a round trip through this version.

The evaluator asks the source, not a name: a `Waveform` or `Recorded`
source evaluates itself; the others read `SignalManager` by the name
their kind gives. `SignalManager` stays the one place live and stored
signals meet.

## 3. The soundtrack

Today the analysed audio file is in memory only: an animation whose
tracks read `amplitude` loads with nothing to read until the file is
loaded again by hand (BACKLOG: "audio-file signal tracks not loaded").

- The animation holds its **soundtrack**: the file's path (desktop), or
  its name (web, where a page cannot reopen a path: the track editor
  asks for the file again). Loading the animation loads and analyses it.
- One soundtrack an animation, as today. The track editor's Audio
  source shows it and offers **Load audio file...**; the Animation panel
  shows it with the playback controls beside **Sync audio**.
- The video export's audio defaults to the soundtrack (its own setting
  stays, for a different file).

## 4. OSC

**Two transports, one producer.** Every OSC message's first number is
the value of a live signal named by its address (`/1/fader1`); bundles
are opened; strings and blobs are ignored. `rosc` parses (decision 4).

| | desktop | web |
|---|---|---|
| UDP | listens on a port (default 9000), a thread, as osc-input.md | -- (a page cannot receive UDP) |
| WebSocket | a **client** to a URL (decision 2), `tungstenite`, a thread | a client, the browser's `WebSocket` |

- A WebSocket frame is one OSC packet, binary (the convention of
  osc.js-based bridges). **To verify against a real bridge** before
  building the web half: Open Stage Control, and osc.js's own.
- The settings -- UDP on/off and port, WebSocket URL, connect on start --
  are the machine's (`SystemSettings::osc`), shown in the track editor's
  OSC source with the connection's state.
- **Picking an address**: the OSC source lists the addresses seen, each
  with its value, newest first; **Learn** takes the next address that
  moves. The input range maps a controller's 0-127 or -1..1 onto 0-1.

**Browsers and localhost** (as found 2026-12-17; to test in each before
the web half is called done):

- *Chrome*: a public HTTPS page connecting to a loopback address asks
  the user's permission (Local Network Access, from Chrome 142;
  WebSockets reported covered from about Chrome 147, permission
  `loopback-network`). A page served from localhost is not asked.
  ([Chrome for Developers](https://developer.chrome.com/docs/modern-web-guidance/guides/security/local-network-access))
- *Safari*: `ws://` from an `https://` page is mixed content and blocked;
  only `wss://` with a certificate the browser trusts works.
  ([WebKit bug 171934](https://bugs.webkit.org/show_bug.cgi?id=171934))
- *Firefox*: not confirmed; to test.

So the web half says, when a connection fails, what the browser may
need (Chrome's permission; Safari's `wss://`), and running the web app
from localhost avoids the question. The desktop has none of this.

## 5. Recording a live source

A video renders from stored data, not from what arrives while it
renders: live sources are not exported today (`tracks_missing_signals`
warns). Decision 3: a live source (Live capture, OSC) gets **Record**.

- Record arms the track; playing the animation then writes the source's
  value at each frame of the timeline into a `Recorded` source on that
  track (100 Hz, like a waveform), replacing the live one when the take
  ends. Undo is the track's previous source.
- The samples are saved inline with the track (a minute is 6,000
  numbers), so the `.anim` carries the performance; **Save as
  .signal...** writes one out.
- A recorded track exports like any other.

## 6. The track editor, as it will look

```
Type: Keyframes | Signal | (Scripts in the target picker)
Target: ...
Source: [Waveform v]                    <- Waveform / Audio file / Live capture / Signal file / OSC / Recorded
  Waveform: Sine  Frequency 0.5 Hz  Phase 0     (per kind, its own controls)
  Value now: ███████░░░ 0.71                    (the meter, every kind)
Output min / max, smoothing, start / end, fades  (as today)
```

Edits apply as they are made, as for keyframes today; Add creates on
Confirm.

## 7. Stages, each with its gate

1. **The model.** `SignalSource`; the evaluator by source; old files'
   tracks and generators converted on load. Gates (CPU): every old kind
   loads to the right source and plays the same values; a waveform track
   evaluates as its generator did; save and load round-trip.
2. **The track editor and the Signals panel gone.** The source picker and
   each kind's section (Waveform, Audio file with load, BPM override and
   meter; Live capture with device, start/stop and level; Signal file
   with load and save); the soundtrack in the animation and in the
   Animation panel; the panel, its menu row and compact slot removed. No
   new tests for layout (the user's rule); the evaluator's are stage 1's.
3. **OSC on the desktop.** `rosc`, `tungstenite`; the UDP listener and the
   WebSocket client as producers; `SystemSettings::osc`; the OSC source
   with addresses seen, Learn and the input range. Gates: messages and
   bundles parsed into values (CPU, packets built by `rosc`); a real UDP
   round trip on loopback; a WebSocket round trip against a test server
   in the test.
4. **OSC on the web.** The browser `WebSocket`; the failure messages;
   tried in Chrome, Firefox and Safari (or as many as are at hand) from
   the deployed page and from localhost.
5. **Recording.** Record on Live and OSC sources; the inline samples;
   Save as .signal. Gate: a recorded take plays back the values that were
   live at each frame, and a video export reads it.
6. **Docs**: ANIMATION.md's Signals and panels sections rewritten,
   UI.md, BACKLOG's signal items, osc-input.md archived as superseded;
   an example bridge (`scripts/osc_bridge.py`, MIDI CC to OSC over UDP,
   from osc-input.md).

## 8. Decided (the user, 2026-12-17)

1. **A waveform belongs to its track**, not shared by name; old
   generators are copied into each track that read them.
2. **The desktop is a WebSocket client**, like the web; it also listens
   for OSC over UDP.
3. **Recording a live source into a stored signal**, so a performance can
   be exported: yes, in this work.
4. **Dependencies**: `rosc` (both builds) and `tungstenite` (desktop).

## 9. Not in this

OSC output (sending); OSC query; MIDI directly (the bridge script stands
in); several soundtracks; a WebSocket server in the desktop app.

## 10. As built

### Stage 1, the model (2026-12-17)

- `animation::SignalSource` (Audio, Live, File, Osc with its input range,
  Waveform, Recorded) on `TrackSource::Signal` as `source`, optional: a
  file from before reads `None`, which reads by name as before, until
  `Animation::adopt_generators` (called by `from_json_value`, so every
  loader: the app, the CLI, the gallery and Python modules) names it.
- **A waveform is computed where it is read**, not rendered into the
  manager: `GeneratorConfig::value_at(t, duration)` is the two samples
  about `t`, linearly mixed, as the rendered signal is read; noise jumps
  its generator ahead to the sample (`lcg_advance`). Equal to the
  rendered reading at every time tried, every waveform
  (`a_waveform_read_directly_is_the_rendered_one`), so a converted track
  plays its generator's values exactly
  (`a_waveform_track_plays_its_generators_values`). The track's
  `signal_name` is the noise seed, as the generator's name was.
- `signal_raw_value` is the one reading: the controller's evaluation, its
  held values, and so every export, use it. The export no longer warns of
  a waveform or recording "missing" its signal.
- **A generator this build cannot read** (a newer waveform kind, set aside
  on load) is dropped with the list after the move: it had a place in the
  list to go back to, and the list is not written again. Its track plays
  nothing, as before. `a_newer_animation_keeps_what_it_cannot_read`
  changed to say this; an unknown top-level field is still kept.
- Generators that no track read are dropped too (the Signals panel was
  their only home).

### Stage 2, the track editor (2026-12-17)

- **The Signals panel is gone**: `PanelType::Signal` (now 30 panels), its
  Window-menu row, its compact slot, `signal_panel.rs` and its locale
  keys. Its controls are functions in `ui/signal_sources.rs`
  (`audio_file`, `bpm_row`, `live_capture`, `signal_files`, `meter`,
  `soundtrack_row`), drawn by the track editor through a
  `SourcesContext` (the audio, the capture, the signals, the file
  requests) the dock builds each frame; `SignalSourcesState` keeps the
  capture devices, the BPM set over the detected one and the loaded
  `.signal` names.
- **The source picker** (`track_editor::render_signal_source`): Waveform,
  Audio file, Live capture, Signal file; Recorded is shown only on a
  recorded track (a take is made, not chosen); OSC waits for stage 3
  (an OSC track shows as Signal file meanwhile, its name kept). Choosing
  a kind starts it on what it most likely reads (a 1 Hz sine named
  `wave_N`, `amplitude`, `live_amplitude`, the first loaded file). Each
  named kind's list shows every name's value now; under every kind a
  **value now** meter reads `signal_raw_value` at the playhead. A new
  signal track starts on a 1 Hz sine.
- **The BPM set over the detected one** now also re-imports the signals
  into `SignalManager`: the panel regenerated `beat` and `beat_phase` in
  the audio manager only, so a track read the old grid until the next
  load.
- **The soundtrack**: `Animation::soundtrack` (the path, written only when
  set), set when the desktop loads an audio file with an animation open;
  `App::sync_soundtrack` loads and analyses it once a path (each frame's
  animation update and the video export's start), a missing file logged
  once. The Animation panel's row shows it with Load and its own
  play/pause, stop and position; the export window's audio starts as it.
  **Not yet on the web**: the browser's picker hands over the bytes
  without the name, so a web load names no soundtrack (section 3 wanted
  its name). The API's copy of an animation never carries the path
  (`api::sync`).
- Comments and docs that named the panel were rewritten (ANIMATION.md's
  Animation panel, track editor, signal sources and generators sections;
  UI.md; ARCHITECTURE.md; CLAUDE.md's panel count) -- stage 6 keeps the
  rest (BACKLOG, osc-input.md, the bridge script).

### Stage 3, OSC on the desktop (2026-12-17)

- `signal/osc.rs`, gated on `web-app` (so are `rosc` 0.11 and
  `tungstenite` 0.30, optional dependencies the feature turns on; the
  gallery and Python modules build neither). `OscValues` (address ->
  latest value, the message count it arrived at, Learn); `OscProducer`
  in the `SignalManager`, registered at startup beside live capture, for
  names starting `/` only; `OscInput` (the desktop's) runs a UDP thread
  and a WebSocket-client thread as `SystemSettings::osc` enables them,
  restarting a transport only when its own settings change.
- **Settings**: UDP on/off, port, **Other devices** (every interface, on
  by default so a phone's controller can send; off binds 127.0.0.1), and
  WebSocket on/off with its address -- `OscSettings` in
  `storage::settings`, written only once changed. No separate "connect
  on start": what is enabled is started with the app. The dock saves
  them when the track editor changes them.
- **The OSC source** in the track editor: the transports with their
  states (off, connecting, listening on N, connected, the error), the
  address combo of those seen with values, Learn, the input range. The
  editor repaints every 50 ms while an OSC source is shown, as values
  arrive between frames.
- tungstenite without TLS: `wss://` is refused on the desktop (a bridge
  is local). A connect to an unreachable host may block for long; the
  thread is left to end by itself rather than joined. The UDP thread is
  joined (up to 200 ms) so its port is free for a restart.
- Gates: `messages_and_bundles_become_values` (packets built by rosc's
  encoder: first number, booleans, nested bundles, garbage),
  `learn_takes_the_next_address_that_moves`,
  `the_producer_reads_addresses_only`, `a_udp_packet_on_loopback_arrives`
  (port 0, 127.0.0.1), `a_websocket_frame_arrives` (a tungstenite server
  in the test).
- On the web, `OscInput` is a stub keeping the settings until stage 4.

### Stage 4, OSC on the web (2026-12-17)

- The web's `OscInput` (`signal/osc.rs`, `mod web`): a `web_sys::WebSocket`
  with `binaryType = arraybuffer`, its four handlers kept with it and
  cleared when it is dropped; each binary frame to `OscValues::receive`.
  The state is set by the handlers (connecting, connected, the failure);
  `OscInput::tick`, called each frame from `update_animation` (a no-op
  on the desktop, whose threads retry by themselves), opens a new socket
  2 s after one closed. A malformed address (the constructor throws) is
  not retried. The UDP row is not drawn on the web.
- **The failure message** cannot say why (a browser tells a page
  nothing): on an `https:` page with a `ws://` address it names Safari's
  mixed-content refusal and Chrome's local-network permission; otherwise
  it asks whether the bridge is running.
- `scripts/osc_test_sender.py` (standard library only): a sine, a saw and
  a 0-127 ramp over UDP, or served as a WebSocket (`--ws PORT`), each
  frame one binary OSC packet. The first raw-socket check looked at the
  101 and a frame but not the accept header's value, and the GUID was
  mistyped: the desktop's client refused every handshake (the user, the
  same day). Fixed (39ce7fa2); the script checks its GUID against RFC
  6455's worked example when it starts.
- **Not yet tried in a browser** (the stage's gate: Chrome, Firefox and
  Safari, from the deployed page and from localhost). The web build
  compiles (`cargo check --target wasm32-unknown-unknown`).

### Stage 5, recording (2026-12-17)

- `animation::Take`: `record(time, value)` writes each frame's value at
  its time into 100 Hz samples, the samples between frames on the line
  between them (first written at the rounded sample, which read a ramp
  back 0.3% off: a frame between two samples read toward a sample not
  on its line); before the first frame, its value; `finish` adds one
  sample on the last line's way (the held value would have read the
  last frame short), the value itself when the frame is within 1% of a
  sample (the division would magnify rounding). A time going back ends
  it.
- The track editor's **Record** on Live and OSC sources (`render_record`):
  armed until the animation plays, recording each UI frame the
  animation plays, ended by playback stopping or pausing, a loop, or
  Stop; the take becomes the track's source, named `take_name(from)`.
  `Takes` keeps the take and the source it replaced (**Back to live**),
  reset when the editor opens or closes; changing the source kind drops
  an armed take. A take is recorded only while the editor is open (it
  records as the editor draws).
- **Save as .signal…** puts the take in the `SignalManager` under its
  name and asks the app's existing save (desktop).
- Gate: `a_take_plays_back_the_live_values_and_exports` -- a sine
  recorded at 60 fps from mid-animation reads back within 0.01 at every
  frame, a ramp within 1e-5, the start reads the first value, a loop
  ends the take, and an animation with the recorded track evaluates with
  no signals and is missing none.

### Stage 6, docs (2026-12-17)

- ANIMATION.md: the Signals panel's sections rewritten as each stage
  landed (the Animation panel's soundtrack; the track editor's sources;
  *Signal sources*, *OSC input*, *Recording*); UI.md, ARCHITECTURE.md,
  CLAUDE.md (30 panels; `SystemSettings::osc`; rosc and tungstenite).
- osc-input.md archived as superseded
  (`docs/archive/experimental/osc-input.md`).
- `scripts/osc_bridge.py`: MIDI control changes to `/midi/cc/<n>` over
  UDP (mido; OSC encoded by hand, as the test sender does).
- BACKLOG: what is left (above, and *App, UI and code health*).
