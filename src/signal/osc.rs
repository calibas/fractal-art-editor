//! **OSC input** (docs/archive/projects/signals-in-tracks.md, section 4): Open
//! Sound Control messages as live signals, one an address.
//!
//! Every message's first number is the value of the signal its address
//! names (`/1/fader1`); a bundle's messages are taken in turn; strings,
//! blobs and the rest are ignored. Two transports feed one set of values:
//! a UDP listener (desktop) and a WebSocket client (desktop and web), each
//! WebSocket binary frame one OSC packet, as osc.js-style bridges send
//! them. A signal track with an OSC source reads its address's value
//! through `OscProducer` in the `SignalManager`, like live capture.
//!
//! The transports are the machine's (`SystemSettings::osc`): what is
//! enabled is started with the app.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::{Signal, SignalProducer};

pub use crate::storage::settings::OscSettings;

/// One address's latest value, and the message count when it arrived.
#[derive(Debug, Clone, Copy)]
struct Seen {
    value: f32,
    at: u64,
}

#[derive(Default)]
struct Shared {
    seen: HashMap<String, Seen>,
    messages: u64,
    /// Learn: the next address whose value moves is taken.
    learning: bool,
    learned: Option<String>,
}

/// **The values received**, by address, shared by the transports (which
/// write) and the producer and the track editor (which read).
#[derive(Clone, Default)]
pub struct OscValues(Arc<Mutex<Shared>>);

impl OscValues {
    fn lock(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Take one OSC packet's values; returns the messages that carried a
    /// number. A packet that does not decode is dropped.
    pub fn receive(&self, bytes: &[u8]) -> usize {
        match rosc::decoder::decode_udp(bytes) {
            Ok((_, packet)) => self.take(&packet),
            Err(e) => {
                log::debug!("OSC: a packet that does not decode ({e:?})");
                0
            }
        }
    }

    fn take(&self, packet: &rosc::OscPacket) -> usize {
        match packet {
            rosc::OscPacket::Message(m) => match first_number(&m.args) {
                Some(v) => {
                    self.set(&m.addr, v);
                    1
                }
                None => 0,
            },
            rosc::OscPacket::Bundle(b) => b.content.iter().map(|p| self.take(p)).sum(),
        }
    }

    /// An address's value now.
    pub fn set(&self, address: &str, value: f32) {
        let mut s = self.lock();
        s.messages += 1;
        let at = s.messages;
        let moved = s.seen.get(address).is_none_or(|old| old.value != value);
        if s.learning && moved {
            s.learning = false;
            s.learned = Some(address.to_string());
        }
        s.seen.insert(address.to_string(), Seen { value, at });
    }

    /// The latest value at `address`, if one came.
    pub fn value(&self, address: &str) -> Option<f32> {
        self.lock().seen.get(address).map(|s| s.value)
    }

    /// Every address seen with its value, the latest to arrive first.
    pub fn addresses(&self) -> Vec<(String, f32)> {
        let s = self.lock();
        let mut all: Vec<(&String, &Seen)> = s.seen.iter().collect();
        all.sort_by(|a, b| b.1.at.cmp(&a.1.at).then_with(|| a.0.cmp(b.0)));
        all.into_iter().map(|(a, s)| (a.clone(), s.value)).collect()
    }

    /// Forget every address.
    pub fn clear(&self) {
        let mut s = self.lock();
        s.seen.clear();
    }

    /// Learn: take the next address whose value moves (a new address
    /// counts). `false` stops learning.
    pub fn set_learning(&self, on: bool) {
        let mut s = self.lock();
        s.learning = on;
        s.learned = None;
    }

    pub fn is_learning(&self) -> bool {
        self.lock().learning
    }

    /// The address Learn took, once.
    pub fn take_learned(&self) -> Option<String> {
        self.lock().learned.take()
    }
}

/// A message's first number: floats, integers, a boolean as 0 or 1.
fn first_number(args: &[rosc::OscType]) -> Option<f32> {
    use rosc::OscType as T;
    args.iter().find_map(|a| match a {
        T::Float(f) => Some(*f),
        T::Double(d) => Some(*d as f32),
        T::Int(i) => Some(*i as f32),
        T::Long(l) => Some(*l as f32),
        T::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    })
    .filter(|v| v.is_finite())
}

/// **The values as live signals**, in the `SignalManager`: an address is
/// a signal's name.
pub struct OscProducer(pub OscValues);

impl SignalProducer for OscProducer {
    fn signal_names(&self) -> Vec<String> {
        self.0.addresses().into_iter().map(|(a, _)| a).collect()
    }

    fn get_live_value(&self, name: &str) -> Option<f32> {
        // Only an address: a name that is not one is another source's.
        if !name.starts_with('/') {
            return None;
        }
        self.0.value(name)
    }

    fn get_signal(&self, _name: &str) -> Option<Signal> {
        None
    }

    fn is_active(&self) -> bool {
        true
    }
}

/// A transport's state, as the track editor shows it.
#[derive(Debug, Clone, PartialEq)]
pub enum Link {
    Off,
    /// Connecting, or (after a failure) waiting to try again.
    Connecting,
    /// UDP: listening on this port. WebSocket: connected (the port 0).
    Up(u16),
    Failed(String),
}

#[cfg(not(target_arch = "wasm32"))]
pub use desktop::OscInput;
#[cfg(target_arch = "wasm32")]
pub use web::OscInput;

/// **The web's OSC input**: a WebSocket client, the browser's own. A page
/// cannot receive UDP, so a bridge on this machine or the network relays
/// (docs/archive/projects/signals-in-tracks.md, section 4).
#[cfg(target_arch = "wasm32")]
mod web {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use wasm_bindgen::{closure::Closure, JsCast};

    /// The wait before trying again after a connection ends.
    const RETRY_MS: f64 = 2000.0;

    /// A socket and the handlers it calls, which must live as long.
    struct Socket {
        ws: web_sys::WebSocket,
        _open: Closure<dyn FnMut(web_sys::Event)>,
        _error: Closure<dyn FnMut(web_sys::Event)>,
        _close: Closure<dyn FnMut(web_sys::Event)>,
        _message: Closure<dyn FnMut(web_sys::MessageEvent)>,
    }

    impl Drop for Socket {
        fn drop(&mut self) {
            self.ws.set_onopen(None);
            self.ws.set_onerror(None);
            self.ws.set_onclose(None);
            self.ws.set_onmessage(None);
            let _ = self.ws.close();
        }
    }

    pub struct OscInput {
        pub values: OscValues,
        settings: OscSettings,
        socket: Option<Socket>,
        state: Rc<RefCell<Link>>,
        /// The socket closed (or never opened); `tick` tries again.
        closed: Rc<Cell<bool>>,
        retry_at: Option<f64>,
    }

    impl Default for OscInput {
        fn default() -> Self {
            Self {
                values: OscValues::default(),
                settings: OscSettings::default(),
                socket: None,
                state: Rc::new(RefCell::new(Link::Off)),
                closed: Rc::new(Cell::new(false)),
                retry_at: None,
            }
        }
    }

    /// Why a connection may fail in a browser, as far as a page can tell:
    /// the browser says nothing of the reason.
    fn failure(url: &str) -> String {
        let https = web_sys::window().and_then(|w| w.location().protocol().ok()).is_some_and(|p| p == "https:");
        if https && url.starts_with("ws://") {
            t!("track_editor.osc_web_failed_https").to_string()
        } else {
            t!("track_editor.osc_web_failed").to_string()
        }
    }

    impl OscInput {
        pub fn settings(&self) -> &OscSettings {
            &self.settings
        }

        /// Run by `settings`: the WebSocket reconnected if its settings
        /// changed. UDP is the desktop's.
        pub fn apply(&mut self, settings: &OscSettings) {
            let old = std::mem::replace(&mut self.settings, settings.clone());
            let same = old.websocket == settings.websocket && old.websocket_url == settings.websocket_url;
            if same && (self.socket.is_some() || !settings.websocket) {
                return;
            }
            self.socket = None;
            self.retry_at = None;
            self.closed.set(false);
            *self.state.borrow_mut() = Link::Off;
            if settings.websocket {
                self.connect();
            }
        }

        /// Each frame: a connection that ended is tried again after a wait.
        pub fn tick(&mut self) {
            if !self.settings.websocket || !self.closed.get() {
                return;
            }
            let now = js_sys::Date::now();
            match self.retry_at {
                None => self.retry_at = Some(now + RETRY_MS),
                Some(at) if now >= at => {
                    self.retry_at = None;
                    self.connect();
                }
                Some(_) => {}
            }
        }

        fn connect(&mut self) {
            self.socket = None;
            self.closed.set(false);
            let url = self.settings.websocket_url.clone();
            *self.state.borrow_mut() = Link::Connecting;
            let ws = match web_sys::WebSocket::new(&url) {
                Ok(ws) => ws,
                Err(e) => {
                    // A malformed address: no retry will mend it.
                    let why = e.as_string().unwrap_or_else(|| format!("{e:?}"));
                    *self.state.borrow_mut() = Link::Failed(why);
                    return;
                }
            };
            ws.set_binary_type(web_sys::BinaryType::Arraybuffer);
            let state = self.state.clone();
            let open = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
                *state.borrow_mut() = Link::Up(0);
            });
            let (state, u) = (self.state.clone(), url.clone());
            let error = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
                *state.borrow_mut() = Link::Failed(failure(&u));
            });
            let (state, closed) = (self.state.clone(), self.closed.clone());
            let close = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
                let mut s = state.borrow_mut();
                if *s == Link::Up(0) {
                    *s = Link::Failed(t!("track_editor.osc_closed").to_string());
                } else if *s == Link::Connecting {
                    *s = Link::Failed(failure(&url));
                }
                closed.set(true);
            });
            let values = self.values.clone();
            let message = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |e: web_sys::MessageEvent| {
                // One OSC packet a binary frame; text frames are not OSC.
                if let Ok(buffer) = e.data().dyn_into::<js_sys::ArrayBuffer>() {
                    values.receive(&js_sys::Uint8Array::new(&buffer).to_vec());
                }
            });
            ws.set_onopen(Some(open.as_ref().unchecked_ref()));
            ws.set_onerror(Some(error.as_ref().unchecked_ref()));
            ws.set_onclose(Some(close.as_ref().unchecked_ref()));
            ws.set_onmessage(Some(message.as_ref().unchecked_ref()));
            self.socket = Some(Socket { ws, _open: open, _error: error, _close: close, _message: message });
        }

        pub fn udp_state(&self) -> Link {
            Link::Off
        }

        pub fn websocket_state(&self) -> Link {
            if self.settings.websocket { self.state.borrow().clone() } else { Link::Off }
        }

        pub fn producer(&self) -> Box<dyn SignalProducer> {
            Box::new(OscProducer(self.values.clone()))
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    /// How often a blocked read looks at its stop flag.
    const POLL: Duration = Duration::from_millis(200);
    /// The wait before a WebSocket tries again.
    const RETRY: Duration = Duration::from_secs(2);

    struct Worker {
        stop: Arc<AtomicBool>,
        state: Arc<Mutex<Link>>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl Worker {
        fn state(&self) -> Link {
            self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
        }

        /// Stop it; `join` waits for the thread (a UDP port to be free).
        fn stop(mut self, join: bool) {
            self.stop.store(true, Ordering::Relaxed);
            if let (true, Some(h)) = (join, self.handle.take()) {
                let _ = h.join();
            }
        }
    }

    fn set(state: &Mutex<Link>, link: Link) {
        *state.lock().unwrap_or_else(|e| e.into_inner()) = link;
    }

    /// **The desktop's OSC input**: the values and the transports the
    /// settings enable.
    pub struct OscInput {
        pub values: OscValues,
        settings: OscSettings,
        udp: Option<Worker>,
        websocket: Option<Worker>,
    }

    impl Default for OscInput {
        fn default() -> Self {
            Self { values: OscValues::default(), settings: OscSettings::default(), udp: None, websocket: None }
        }
    }

    impl OscInput {
        /// The settings it runs by.
        pub fn settings(&self) -> &OscSettings {
            &self.settings
        }

        /// Run by `settings`: each transport whose settings changed is
        /// stopped, and started again if enabled.
        pub fn apply(&mut self, settings: &OscSettings) {
            let old = std::mem::replace(&mut self.settings, settings.clone());
            let udp_same = old.udp == settings.udp && old.udp_port == settings.udp_port && old.udp_any_host == settings.udp_any_host;
            if !udp_same || (settings.udp && self.udp.is_none()) {
                if let Some(w) = self.udp.take() {
                    w.stop(true);
                }
                if settings.udp {
                    self.udp = Some(self.start_udp());
                }
            }
            let ws_same = old.websocket == settings.websocket && old.websocket_url == settings.websocket_url;
            if !ws_same || (settings.websocket && self.websocket.is_none()) {
                if let Some(w) = self.websocket.take() {
                    // A connect to an unreachable host can block for long;
                    // the thread ends by itself.
                    w.stop(false);
                }
                if settings.websocket {
                    self.websocket = Some(self.start_websocket());
                }
            }
        }

        /// Each frame: nothing (the threads retry by themselves).
        pub fn tick(&mut self) {}

        pub fn udp_state(&self) -> Link {
            self.udp.as_ref().map_or(Link::Off, Worker::state)
        }

        pub fn websocket_state(&self) -> Link {
            self.websocket.as_ref().map_or(Link::Off, Worker::state)
        }

        /// The values as live signals, for the `SignalManager`.
        pub fn producer(&self) -> Box<dyn SignalProducer> {
            Box::new(OscProducer(self.values.clone()))
        }

        fn start_udp(&self) -> Worker {
            let stop = Arc::new(AtomicBool::new(false));
            let state = Arc::new(Mutex::new(Link::Connecting));
            let (values, port, any) = (self.values.clone(), self.settings.udp_port, self.settings.udp_any_host);
            let (s, st) = (stop.clone(), state.clone());
            let handle = std::thread::Builder::new()
                .name("osc-udp".into())
                .spawn(move || udp_thread(values, port, any, s, st))
                .ok();
            Worker { stop, state, handle }
        }

        fn start_websocket(&self) -> Worker {
            let stop = Arc::new(AtomicBool::new(false));
            let state = Arc::new(Mutex::new(Link::Connecting));
            let (values, url) = (self.values.clone(), self.settings.websocket_url.clone());
            let (s, st) = (stop.clone(), state.clone());
            let handle = std::thread::Builder::new()
                .name("osc-websocket".into())
                .spawn(move || websocket_thread(values, url, s, st))
                .ok();
            Worker { stop, state, handle }
        }
    }

    impl Drop for OscInput {
        fn drop(&mut self) {
            if let Some(w) = self.udp.take() {
                w.stop(false);
            }
            if let Some(w) = self.websocket.take() {
                w.stop(false);
            }
        }
    }

    fn timed_out(e: &std::io::Error) -> bool {
        matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut)
    }

    fn udp_thread(values: OscValues, port: u16, any_host: bool, stop: Arc<AtomicBool>, state: Arc<Mutex<Link>>) {
        let host = if any_host { "0.0.0.0" } else { "127.0.0.1" };
        let socket = match std::net::UdpSocket::bind((host, port)) {
            Ok(s) => s,
            Err(e) => {
                log::warn!("OSC: cannot listen on UDP {host}:{port}: {e}");
                set(&state, Link::Failed(e.to_string()));
                return;
            }
        };
        let _ = socket.set_read_timeout(Some(POLL));
        let bound = socket.local_addr().map(|a| a.port()).unwrap_or(port);
        log::info!("OSC: listening on UDP {host}:{bound}");
        set(&state, Link::Up(bound));
        // The largest datagram there is.
        let mut buf = vec![0u8; 65536];
        while !stop.load(Ordering::Relaxed) {
            match socket.recv_from(&mut buf) {
                Ok((n, _)) => {
                    values.receive(&buf[..n]);
                }
                Err(e) if timed_out(&e) => {}
                // Windows reports an earlier send's ICMP refusal on the
                // next read (WSAECONNRESET); the socket is fine.
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => {}
                Err(e) => {
                    log::warn!("OSC: UDP read failed: {e}");
                    set(&state, Link::Failed(e.to_string()));
                    return;
                }
            }
        }
        set(&state, Link::Off);
    }

    fn websocket_thread(values: OscValues, url: String, stop: Arc<AtomicBool>, state: Arc<Mutex<Link>>) {
        use tungstenite::{stream::MaybeTlsStream, Message};
        while !stop.load(Ordering::Relaxed) {
            set(&state, Link::Connecting);
            match tungstenite::connect(url.as_str()) {
                Ok((mut socket, _)) => {
                    if let MaybeTlsStream::Plain(s) = socket.get_mut() {
                        let _ = s.set_read_timeout(Some(POLL));
                    }
                    log::info!("OSC: connected to {url}");
                    set(&state, Link::Up(0));
                    while !stop.load(Ordering::Relaxed) {
                        match socket.read() {
                            Ok(Message::Binary(bytes)) => {
                                values.receive(&bytes);
                            }
                            Ok(Message::Close(_)) => {
                                set(&state, Link::Failed("closed by the server".into()));
                                break;
                            }
                            Ok(_) => {}
                            Err(tungstenite::Error::Io(e)) if timed_out(&e) => {}
                            Err(e) => {
                                set(&state, Link::Failed(e.to_string()));
                                break;
                            }
                        }
                    }
                    let _ = socket.close(None);
                }
                Err(e) => {
                    log::debug!("OSC: cannot connect to {url}: {e}");
                    set(&state, Link::Failed(e.to_string()));
                }
            }
            // Try again, unless stopped.
            let mut waited = Duration::ZERO;
            while waited < RETRY && !stop.load(Ordering::Relaxed) {
                std::thread::sleep(POLL);
                waited += POLL;
            }
        }
        set(&state, Link::Off);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rosc::{encoder, OscBundle, OscMessage, OscPacket, OscTime, OscType};

    fn message(addr: &str, args: Vec<OscType>) -> OscPacket {
        OscPacket::Message(OscMessage { addr: addr.to_string(), args })
    }

    fn bytes(p: &OscPacket) -> Vec<u8> {
        encoder::encode(p).unwrap()
    }

    #[test]
    fn messages_and_bundles_become_values() {
        let v = OscValues::default();
        assert_eq!(v.receive(&bytes(&message("/1/fader1", vec![OscType::Float(0.25)]))), 1);
        assert_eq!(v.value("/1/fader1"), Some(0.25));
        // The first NUMBER counts, whatever comes before it.
        v.receive(&bytes(&message("/knob", vec![OscType::String("x".into()), OscType::Int(64)])));
        assert_eq!(v.value("/knob"), Some(64.0));
        v.receive(&bytes(&message("/toggle", vec![OscType::Bool(true)])));
        assert_eq!(v.value("/toggle"), Some(1.0));
        // A message with no number is ignored.
        assert_eq!(v.receive(&bytes(&message("/text", vec![OscType::String("hi".into())]))), 0);
        assert_eq!(v.value("/text"), None);
        // A bundle, nested: every message in it.
        let inner = OscPacket::Bundle(OscBundle {
            timetag: OscTime { seconds: 0, fractional: 1 },
            content: vec![message("/b", vec![OscType::Double(0.5)])],
        });
        let outer = OscPacket::Bundle(OscBundle {
            timetag: OscTime { seconds: 0, fractional: 1 },
            content: vec![message("/a", vec![OscType::Long(3)]), inner],
        });
        assert_eq!(v.receive(&bytes(&outer)), 2);
        assert_eq!((v.value("/a"), v.value("/b")), (Some(3.0), Some(0.5)));
        // Garbage is dropped.
        assert_eq!(v.receive(&[1, 2, 3]), 0);
        // The latest first.
        assert_eq!(v.addresses()[0].0, "/b");
    }

    #[test]
    fn learn_takes_the_next_address_that_moves() {
        let v = OscValues::default();
        v.set("/still", 0.5);
        v.set_learning(true);
        // The same value again: not a move.
        v.set("/still", 0.5);
        assert!(v.is_learning());
        v.set("/moving", 0.1);
        assert!(!v.is_learning());
        assert_eq!(v.take_learned().as_deref(), Some("/moving"));
        assert_eq!(v.take_learned(), None);
    }

    #[test]
    fn the_producer_reads_addresses_only() {
        let v = OscValues::default();
        v.set("/x", 0.75);
        let p = OscProducer(v);
        assert_eq!(p.get_live_value("/x"), Some(0.75));
        assert_eq!(p.get_live_value("amplitude"), None);
        assert_eq!(p.signal_names(), vec!["/x".to_string()]);
    }

    /// Poll until `f` holds, for up to five seconds.
    #[cfg(not(target_arch = "wasm32"))]
    fn eventually(mut f: impl FnMut() -> bool) -> bool {
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_secs(5) {
            if f() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        false
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_udp_packet_on_loopback_arrives() {
        let mut input = OscInput::default();
        // Port 0: the system's choice; this machine only.
        input.apply(&OscSettings { udp: true, udp_port: 0, udp_any_host: false, ..OscSettings::default() });
        let mut port = 0;
        assert!(eventually(|| match input.udp_state() {
            Link::Up(p) => {
                port = p;
                true
            }
            _ => false,
        }), "the listener never came up: {:?}", input.udp_state());
        let sender = std::net::UdpSocket::bind(("127.0.0.1", 0)).unwrap();
        sender.send_to(&bytes(&message("/udp", vec![OscType::Float(0.5)])), ("127.0.0.1", port)).unwrap();
        assert!(eventually(|| input.values.value("/udp") == Some(0.5)));
        input.apply(&OscSettings::default());
        assert_eq!(input.udp_state(), Link::Off);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_websocket_frame_arrives() {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let packet = bytes(&message("/ws", vec![OscType::Float(0.125)]));
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(stream).unwrap();
            ws.send(tungstenite::Message::Binary(packet.into())).unwrap();
            // Held open until the client has read it and closes.
            let _ = ws.read();
        });
        let mut input = OscInput::default();
        input.apply(&OscSettings { websocket: true, websocket_url: format!("ws://127.0.0.1:{port}"), ..OscSettings::default() });
        assert!(eventually(|| input.values.value("/ws") == Some(0.125)), "{:?}", input.websocket_state());
        input.apply(&OscSettings::default());
        drop(input);
        let _ = server.join();
    }
}
