//! Background link to the earbuds: finds them, keeps the control link alive, tracks state.
//!
//! Two threads per connection: a reader that blocks on the socket and wakes only when the buds
//! send something, and a worker that sleeps until there is a command to send or a keepalive is due.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::protocol::{self as p, cmd, Battery, CustomEq, DynSlider, Frame, FrameDecoder, GestureEvent, PairedDevice, Req};
use crate::winbt::{self, RfcommSocket};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(2);
const REQUEST_RETRIES: usize = 3;
/// The device report asks many things the buds may not know; don't wait long for each.
const PROBE_TIMEOUT: Duration = Duration::from_millis(1200);
const KEEPALIVE_AFTER: Duration = Duration::from_secs(30);
const WAIT_POLL: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Link {
    #[default]
    Searching,
    /// No buds chosen yet: the window shows the buds picker.
    Choose,
    /// The chosen buds are no longer paired with this PC.
    NoDevice,
    Waiting,
    Connecting,
    Connected,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct State {
    pub link: Link,
    pub name: String,
    pub mac: String,
    pub address: u64,
    /// The model ID the buds report (`0103`); tells tested models from new ones.
    pub product_id: Option<u32>,
    pub firmware: String,
    pub battery: [Option<Battery>; 3], // left, right, case
    pub wear: [Option<u8>; 2],
    pub anc: Option<u8>,
    pub anc_cycle: u8, // bitmask of anc modes
    pub gestures: BTreeMap<(u8, u16), u8>,
    pub game_mode: Option<bool>,
    pub multipoint: Option<bool>,
    pub dynamic_audio: Option<bool>,
    pub dynamic: [Option<DynSlider>; 3],
    pub eq: Option<u8>,
    pub custom_eqs: Vec<CustomEq>,
    pub volume_boost: Option<bool>,
    pub wind_noise: Option<bool>,
    pub devices: Vec<PairedDevice>,
    /// Most recent live gesture and a counter so repeats of the same gesture are still seen.
    pub last_gesture: Option<(u32, GestureEvent)>,
}

/// Replies to a list of requests, in order (None = no reply).
pub type ProbeResult = Vec<(Req, Option<Vec<u8>>)>;

enum Job {
    Req(u16, Vec<u8>),
    /// Send each request once and hand back the raw replies (for the device report).
    Probe(Vec<Req>, Sender<ProbeResult>),
    Wake,
}

#[derive(Default)]
struct Pending {
    want: Option<u16>,
    frame: Option<Frame>,
}

struct Inner {
    state: Mutex<State>,
    on_change: Box<dyn Fn(State) + Send + Sync>,
    jobs: Sender<Job>,
    stop: AtomicBool,
    /// The buds the user picked; None until they choose.
    chosen: Mutex<Option<u64>>,
    force: (Mutex<bool>, Condvar),
    sock: Mutex<Option<Arc<RfcommSocket>>>,
    pending: (Mutex<Pending>, Condvar),
    link_dead: AtomicBool,
    last_rx: Mutex<Instant>,
}

#[derive(Clone)]
pub struct Client {
    inner: Arc<Inner>,
}

impl Client {
    pub fn start(chosen: Option<u64>, on_change: impl Fn(State) + Send + Sync + 'static) -> Self {
        let (tx, rx) = channel();
        let inner = Arc::new(Inner {
            state: Mutex::new(State::default()),
            on_change: Box::new(on_change),
            jobs: tx,
            stop: AtomicBool::new(false),
            chosen: Mutex::new(chosen),
            force: (Mutex::new(false), Condvar::new()),
            sock: Mutex::new(None),
            pending: (Mutex::new(Pending::default()), Condvar::new()),
            link_dead: AtomicBool::new(false),
            last_rx: Mutex::new(Instant::now()),
        });
        let worker = inner.clone();
        thread::Builder::new().name("buds-link".into()).spawn(move || worker.run(rx)).expect("spawn link thread");
        Self { inner }
    }

    pub fn stop(&self) {
        let i = &self.inner;
        i.stop.store(true, Ordering::SeqCst);
        self.connect_now();
        let _ = i.jobs.send(Job::Wake);
        if let Some(s) = i.sock.lock().unwrap().as_ref() {
            s.shutdown();
        }
    }

    /// Open the control link even if Windows is not using the buds; this pulls them to this PC.
    pub fn connect_now(&self) {
        let (lock, cv) = &self.inner.force;
        *lock.lock().unwrap() = true;
        cv.notify_all();
    }

    /// Switch to other buds: drops the current link and connects to the new ones.
    pub fn select(&self, address: u64) {
        *self.inner.chosen.lock().unwrap() = Some(address);
        if let Some(s) = self.inner.sock.lock().unwrap().as_ref() {
            s.shutdown();
        }
        self.connect_now();
    }

    /// Send read-only requests once each; the replies arrive on the returned channel
    /// (only while connected).
    pub fn probe(&self, reqs: Vec<Req>) -> Receiver<ProbeResult> {
        let (tx, rx) = channel();
        let _ = self.inner.jobs.send(Job::Probe(reqs, tx));
        rx
    }

    fn submit(&self, (code, payload): Req) {
        let _ = self.inner.jobs.send(Job::Req(code, payload));
    }

    pub fn set_anc(&self, mode: u8) {
        self.submit(p::anc_set(mode));
        self.submit(p::anc_req(p::anc::PARAM_MODE));
    }
    pub fn set_anc_cycle(&self, mask: u8) {
        self.submit(p::anc_cycle_set(mask));
        self.submit(p::anc_req(p::anc::PARAM_CYCLE));
    }
    pub fn set_gesture(&self, side: u8, gesture: u16, action: u8) {
        self.submit(p::touch_set(side, gesture, action));
        self.submit(p::touch_req());
    }
    pub fn set_misc(&self, kind: u8, on: bool) {
        self.submit(p::misc_set(kind, on));
        self.submit(p::misc_req(&[kind]));
    }
    pub fn set_eq(&self, preset: u8) {
        self.submit(p::eq_set(preset));
        self.submit((cmd::EQ_REQ, vec![]));
    }
    pub fn set_dynamic_band(&self, band: u8, value: i8) {
        let s = self.inner.state.lock().unwrap().dynamic[band as usize - 1];
        let (lo, hi) = s.map(|s| (s.lo, s.hi)).unwrap_or((-5, 5));
        self.submit(p::dynamic_eq_set(band, value, lo, hi));
        self.submit((cmd::DYNAMIC_EQ_REQ, vec![]));
    }
    pub fn set_custom_eq(&self, eq: &CustomEq, gains: &[i8]) {
        self.submit(p::custom_eq_set(eq, gains));
        self.submit((cmd::EQ_REQ, vec![]));
        self.submit((cmd::CUSTOM_EQ_REQ, vec![]));
    }
    pub fn find_buds(&self, on: bool) {
        self.submit(p::find_buds(on));
    }
    pub fn add_custom_eq(&self, name: &str, gains: &[i8]) {
        self.submit(p::custom_eq_add(name, gains));
        self.submit((cmd::CUSTOM_EQ_REQ, vec![]));
        self.submit((cmd::EQ_REQ, vec![]));
    }
    pub fn rename_custom_eq(&self, eq: &CustomEq, name: &str) {
        self.submit(p::custom_eq_write(p::eq_op::MODIFY, eq.slot, name, eq.lo, eq.hi, &eq.gains));
        self.submit((cmd::CUSTOM_EQ_REQ, vec![]));
        self.submit((cmd::EQ_REQ, vec![]));
    }
    pub fn delete_custom_eq(&self, eq: &CustomEq) {
        self.submit(p::custom_eq_delete(eq));
        self.submit((cmd::CUSTOM_EQ_REQ, vec![]));
        self.submit((cmd::EQ_REQ, vec![]));
    }
    /// Re-read what the buds' own buttons can change. The T310 does not announce those changes,
    /// so this runs when the window is opened and every so often while it is visible.
    pub fn refresh_controls(&self) {
        self.submit(p::anc_req(p::anc::PARAM_MODE));
        self.submit(p::misc_req(&[p::misc::GAME_MODE, p::misc::DYNAMIC_AUDIO, p::misc::MULTIPOINT, p::misc::WIND_NOISE]));
        self.submit((cmd::EQ_REQ, vec![]));
        self.submit((cmd::STATUS_REQ, vec![]));
    }
    pub fn set_volume_boost(&self, on: bool) {
        self.submit(p::volume_boost_set(on));
        self.submit((cmd::VOLUME_BOOST_REQ, vec![]));
    }
}

fn init_jobs() -> Vec<Req> {
    let mut jobs = vec![
        (cmd::PRODUCT_ID_REQ, vec![]),
        (cmd::BATTERY_REQ, vec![]),
        (cmd::FIRMWARE_REQ, vec![]),
        (cmd::STATUS_REQ, vec![]),
        p::anc_req(p::anc::PARAM_MODE),
        p::anc_req(p::anc::PARAM_CYCLE),
        p::touch_req(),
        p::misc_req(&[p::misc::GAME_MODE, p::misc::DYNAMIC_AUDIO, p::misc::MULTIPOINT, p::misc::WIND_NOISE]),
        (cmd::MULTIPOINT_REQ, vec![]),
    ];
    jobs.extend(sound_jobs());
    use p::notify::*;
    jobs.push(p::subscribe(&[BATTERY, STATUS, ANC, SOUND, GAME_MODE, MULTIPOINT, DUAL_STATE, GESTURE]));
    jobs
}

fn sound_jobs() -> Vec<Req> {
    vec![
        (cmd::EQ_REQ, vec![]),
        (cmd::DYNAMIC_EQ_REQ, vec![]),
        (cmd::CUSTOM_EQ_REQ, vec![]),
        (cmd::VOLUME_BOOST_REQ, vec![]),
    ]
}

struct LinkLost;

impl Inner {
    fn stopping(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    fn update(&self, f: impl FnOnce(&mut State)) {
        let snapshot = {
            let mut s = self.state.lock().unwrap();
            let before = s.clone();
            f(&mut s);
            (*s != before).then(|| s.clone())
        };
        if let Some(s) = snapshot {
            (self.on_change)(s);
        }
    }

    /// Sleep until `timeout` passes, `connect_now` is called, or we are stopping.
    fn wait_force(&self, timeout: Duration) -> bool {
        let (lock, cv) = &self.force;
        let guard = lock.lock().unwrap();
        let (guard, _) = cv.wait_timeout_while(guard, timeout, |f| !*f && !self.stopping()).unwrap();
        *guard
    }

    fn run(self: Arc<Self>, rx: Receiver<Job>) {
        let mut backoff = Duration::from_secs(2);
        while !self.stopping() {
            let Some(address) = *self.chosen.lock().unwrap() else {
                self.update(|s| s.link = Link::Choose);
                self.wait_force(Duration::from_secs(5));
                continue;
            };
            if self.state.lock().unwrap().address != address {
                self.update(|s| *s = State { address, ..State::default() });
            }
            let Some(dev) = winbt::paired_devices().into_iter().find(|d| d.address == address) else {
                self.update(|s| s.link = Link::NoDevice);
                self.wait_force(Duration::from_secs(5));
                continue;
            };
            self.update(|s| {
                s.name = dev.name.clone();
                s.mac = winbt::format_mac(dev.address);
            });
            if !dev.connected && !self.wait_force(Duration::ZERO) {
                self.update(|s| s.link = Link::Waiting);
                self.wait_force(WAIT_POLL);
                continue;
            }
            *self.force.0.lock().unwrap() = false;
            if self.stopping() {
                break;
            }

            self.update(|s| s.link = Link::Connecting);
            let sock = RfcommSocket::connect(dev.address, p::VENDOR_UUID)
                .or_else(|_| RfcommSocket::connect(dev.address, p::SPP_UUID));
            let sock = match sock {
                Ok(s) => Arc::new(s),
                Err(_) => {
                    self.update(|s| s.link = Link::Waiting);
                    self.wait_force(backoff);
                    backoff = (backoff * 2).min(Duration::from_secs(30));
                    continue;
                }
            };
            backoff = Duration::from_secs(2);
            *self.sock.lock().unwrap() = Some(sock.clone());
            let _ = self.session(&sock, &rx);
            sock.shutdown();
            *self.sock.lock().unwrap() = None;
            self.update(|s| {
                s.link = Link::Waiting;
                s.battery = [None; 3];
                s.wear = [None; 2];
            });
            if !self.stopping() {
                thread::sleep(Duration::from_secs(1));
            }
        }
    }

    fn session(self: &Arc<Self>, sock: &Arc<RfcommSocket>, rx: &Receiver<Job>) -> Result<(), LinkLost> {
        self.link_dead.store(false, Ordering::SeqCst);
        *self.last_rx.lock().unwrap() = Instant::now();
        let reader = self.clone();
        let rsock = sock.clone();
        thread::Builder::new().name("buds-rx".into()).spawn(move || reader.read_loop(&rsock)).map_err(|_| LinkLost)?;

        self.update(|s| s.link = Link::Connected);
        let mut seq = 0u8;
        for (code, payload) in init_jobs() {
            self.request(sock, &mut seq, code, &payload, REQUEST_RETRIES, REQUEST_TIMEOUT)?;
        }
        while !self.stopping() {
            let idle = KEEPALIVE_AFTER.saturating_sub(self.last_rx.lock().unwrap().elapsed());
            let (job, keepalive) = match rx.recv_timeout(idle) {
                Ok(job) => (job, false),
                Err(RecvTimeoutError::Timeout) => (Job::Req(cmd::BATTERY_REQ, vec![]), true),
                Err(RecvTimeoutError::Disconnected) => return Err(LinkLost),
            };
            if self.link_dead.load(Ordering::SeqCst) {
                return Err(LinkLost);
            }
            match job {
                Job::Req(code, payload) => {
                    let got = self.request(sock, &mut seq, code, &payload, REQUEST_RETRIES, REQUEST_TIMEOUT)?;
                    if keepalive && got.is_none() {
                        return Err(LinkLost);
                    }
                }
                Job::Probe(reqs, tx) => {
                    let mut out = Vec::with_capacity(reqs.len());
                    for (code, payload) in reqs {
                        let got = self.request(sock, &mut seq, code, &payload, 1, PROBE_TIMEOUT)?;
                        out.push(((code, payload), got.map(|f| f.payload)));
                    }
                    let _ = tx.send(out);
                }
                Job::Wake => {}
            }
        }
        Ok(())
    }

    fn request(
        &self,
        sock: &RfcommSocket,
        seq: &mut u8,
        code: u16,
        payload: &[u8],
        tries: usize,
        timeout: Duration,
    ) -> Result<Option<Frame>, LinkLost> {
        let want = code | p::RESPONSE_BIT;
        let (lock, cv) = &self.pending;
        for _ in 0..tries {
            if self.link_dead.load(Ordering::SeqCst) {
                return Err(LinkLost);
            }
            *lock.lock().unwrap() = Pending { want: Some(want), frame: None };
            sock.send_all(&p::encode(code, payload, *seq)).map_err(|_| LinkLost)?;
            *seq = seq.wrapping_add(1);
            let guard = lock.lock().unwrap();
            let (mut guard, _) = cv
                .wait_timeout_while(guard, timeout, |pd| {
                    pd.frame.is_none() && !self.link_dead.load(Ordering::SeqCst)
                })
                .unwrap();
            if let Some(frame) = guard.frame.take() {
                guard.want = None;
                return Ok(Some(frame));
            }
        }
        lock.lock().unwrap().want = None;
        Ok(None)
    }

    fn read_loop(&self, sock: &RfcommSocket) {
        let mut decoder = FrameDecoder::default();
        let mut buf = [0u8; 4096];
        while let Ok(n) = sock.recv(&mut buf) {
            if n == 0 {
                break;
            }
            *self.last_rx.lock().unwrap() = Instant::now();
            for frame in decoder.feed(&buf[..n]) {
                self.dispatch(&frame);
                let (lock, cv) = &self.pending;
                let mut pd = lock.lock().unwrap();
                if pd.want == Some(frame.code) {
                    pd.frame = Some(frame);
                    cv.notify_all();
                }
            }
        }
        self.link_dead.store(true, Ordering::SeqCst);
        self.pending.1.notify_all();
        let _ = self.jobs.send(Job::Wake);
    }

    fn dispatch(&self, f: &Frame) {
        let pl = f.payload.as_slice();
        if f.code == cmd::NOTIFY {
            return self.dispatch_notify(pl);
        }
        if !f.is_response() || !f.ok() {
            return;
        }
        match f.code & !p::RESPONSE_BIT {
            cmd::BATTERY_REQ => self.update(|s| s.battery = p::parse_battery(pl)),
            cmd::PRODUCT_ID_REQ => self.update(|s| s.product_id = p::parse_product_id(pl)),
            cmd::FIRMWARE_REQ => self.update(|s| s.firmware = p::parse_firmware(pl)),
            cmd::STATUS_REQ => self.update(|s| s.wear = p::parse_status(pl)),
            cmd::TOUCH_REQ => self.update(|s| s.gestures.extend(p::parse_touch(pl))),
            cmd::ANC_REQ => self.apply_anc(p::parse_anc(pl)),
            cmd::MISC_REQ => self.update(|s| {
                for (kind, on) in p::parse_misc(pl) {
                    match kind {
                        p::misc::GAME_MODE => s.game_mode = Some(on),
                        p::misc::MULTIPOINT => s.multipoint = Some(on),
                        p::misc::DYNAMIC_AUDIO => s.dynamic_audio = Some(on),
                        p::misc::WIND_NOISE => s.wind_noise = Some(on),
                        _ => {}
                    }
                }
            }),
            cmd::EQ_REQ if pl.len() >= 2 => self.update(|s| s.eq = Some(pl[1])),
            cmd::DYNAMIC_EQ_REQ => self.update(|s| s.dynamic = p::parse_dynamic_eq(pl)),
            cmd::CUSTOM_EQ_REQ => self.update(|s| s.custom_eqs = p::parse_custom_eqs(pl)),
            cmd::VOLUME_BOOST_REQ if pl.len() >= 2 => self.update(|s| s.volume_boost = Some(pl[1] == 1)),
            cmd::MULTIPOINT_REQ => self.update(|s| s.devices = p::parse_multipoint(pl)),
            _ => {}
        }
    }

    fn dispatch_notify(&self, pl: &[u8]) {
        match pl.first() {
            Some(&p::notify::BATTERY) => self.update(|s| {
                for (slot, new) in s.battery.iter_mut().zip(p::parse_battery(pl)) {
                    if new.is_some() {
                        *slot = new;
                    }
                }
            }),
            Some(&p::notify::STATUS) => self.update(|s| s.wear = p::parse_status(pl)),
            Some(&p::notify::ANC) => self.apply_anc(p::parse_anc(pl)),
            Some(&p::notify::GAME_MODE) if pl.len() >= 2 => self.update(|s| s.game_mode = Some(pl[pl.len() - 1] == 1)),
            Some(&p::notify::MULTIPOINT) | Some(&p::notify::DUAL_STATE) => {
                let _ = self.jobs.send(Job::Req(cmd::MULTIPOINT_REQ, vec![]));
            }
            Some(&p::notify::GESTURE) => {
                if let Some(ev) = p::parse_gesture_event(&pl[1..]) {
                    self.update(|s| {
                        let n = s.last_gesture.map_or(0, |(n, _)| n.wrapping_add(1));
                        s.last_gesture = Some((n, ev));
                    });
                }
            }
            Some(&p::notify::SOUND) => {
                for (code, payload) in sound_jobs().into_iter().chain([p::misc_req(&[p::misc::DYNAMIC_AUDIO])]) {
                    let _ = self.jobs.send(Job::Req(code, payload));
                }
            }
            _ => {}
        }
    }

    fn apply_anc(&self, parsed: Option<(u8, u8)>) {
        match parsed {
            Some((p::anc::PARAM_MODE, v)) => self.update(|s| s.anc = Some(v)),
            Some((p::anc::PARAM_CYCLE, v)) => self.update(|s| s.anc_cycle = v),
            _ => {}
        }
    }
}
