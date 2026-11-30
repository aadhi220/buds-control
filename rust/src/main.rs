#![windows_subsystem = "windows"]

mod client;
mod desktop;
mod history;
mod installer;
mod media;
mod settings;
mod protocol;
mod report;
mod tray;
mod updater;
mod winbt;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use slint::{CloseRequestResponse, ComponentHandle, ModelRc, SharedString, Timer, VecModel};

use client::{Client, Link, State};
use protocol::{self as p, anc, misc};
use tray::{MenuState, Tray, TrayEvent};

slint::include_modules!();

/// Alert when a bud drops to this level (and re-arm once it is back above `LOW_REARM`).
const LOW_BATTERY: u8 = 15;
const LOW_REARM: u8 = 20;
const RING_SECONDS: u64 = 30;
/// A bud must stay in (or out of) the case this long before we act; the lid flickers the reading.
const CASE_SETTLE: Duration = Duration::from_secs(1);
/// Only resume if the bud comes back out within this time.
const RESUME_WINDOW: Duration = Duration::from_secs(10 * 60);
const ISSUE_URL: &str = "https://github.com/aadhi220/buds-control/issues/new?template=new-buds.yml";
const GUIDE_URL: &str = "https://github.com/aadhi220/buds-control#request-support-for-other-buds";

/// Case-based auto-pause: a bud going into the case pauses this PC's media; taking it out again resumes
/// what was paused. The T310 has no in-ear sensor, so the case is the only reliable signal.
#[derive(Default)]
struct AutoPause {
    /// Last settled reading: Some(true) = a bud is in the case.
    settled: Option<bool>,
    paused_at: Option<std::time::Instant>,
    /// Both buds were in the case at some point since we paused (usually: put away for now).
    both_in_case: bool,
    timer: Option<Timer>,
}

/// None while disconnected or unknown, so a dropped link is never mistaken for "out of the case".
fn bud_in_case(s: &State) -> Option<bool> {
    if s.link != Link::Connected || s.wear.iter().any(Option::is_none) {
        return None;
    }
    Some(s.wear.contains(&Some(0)))
}

fn auto_pause_update(s: &State) {
    let Some(in_case) = bud_in_case(s) else { return };
    AUTO_PAUSE.with(|ap| {
        let mut ap = ap.borrow_mut();
        // Recorded immediately: closing the lid can drop the link before the settle timer fires.
        if ap.paused_at.is_some() && s.wear.iter().all(|w| *w == Some(0)) {
            ap.both_in_case = true;
        }
        if ap.settled.is_none() {
            ap.settled = Some(in_case); // first reading after connecting: no action
            return;
        }
        let timer = ap.timer.get_or_insert_with(Timer::default);
        timer.start(slint::TimerMode::SingleShot, CASE_SETTLE, || {
            let Some(now_in_case) = bud_in_case(&current()) else { return };
            AUTO_PAUSE.with(|ap| {
                let mut ap = ap.borrow_mut();
                if ap.settled == Some(now_in_case) {
                    return;
                }
                ap.settled = Some(now_in_case);
                if !settings::get_bool("auto_pause", true) {
                    return;
                }
                if now_in_case {
                    if ap.paused_at.is_none() {
                        media::pause();
                        ap.paused_at = Some(std::time::Instant::now());
                        ap.both_in_case = false;
                    }
                } else if let Some(t) = ap.paused_at.take() {
                    let allowed = !ap.both_in_case || settings::get_bool("resume_after_both", false);
                    if allowed && t.elapsed() <= RESUME_WINDOW { media::resume_ours() } else { media::forget() }
                    ap.both_in_case = false;
                }
            });
        });
    });
}


thread_local! {
    /// Latest buds state, kept on the UI thread for callbacks that need it.
    static LAST: RefCell<Option<State>> = const { RefCell::new(None) };
    static RECORDER: RefCell<history::Recorder> = RefCell::new(history::Recorder::default());
    static HIST_HOURS: Cell<u64> = const { Cell::new(24) };
    static LOW_ALERTED: Cell<[bool; 2]> = const { Cell::new([false; 2]) };
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
    static AUTO_PAUSE: RefCell<AutoPause> = RefCell::new(AutoPause::default());
    /// The devices listed in the buds picker, in the order shown.
    static CHOICES: RefCell<Vec<winbt::Device>> = const { RefCell::new(Vec::new()) };
    /// The picker was opened from Settings ("Change buds").
    static PICKING: Cell<bool> = const { Cell::new(false) };
}

/// The buds saved in settings, as a Bluetooth address.
fn saved_buds() -> Option<u64> {
    settings::get_str("device").and_then(|v| u64::from_str_radix(&v, 16).ok())
}

/// Earlier versions picked the buds by name without asking. Keep using those buds after an
/// update (there is battery history), so the picker only appears on a real first run.
fn migrate_saved_buds() -> Option<u64> {
    if let Some(a) = saved_buds() {
        return Some(a);
    }
    if !history::dir().join("battery.csv").exists() {
        return None;
    }
    let dev = winbt::buds_candidates().into_iter().next()?;
    settings::set_str("device", &format!("{:012X}", dev.address));
    Some(dev.address)
}

/// Fill the buds picker: buds connected to this PC first, then other paired buds
/// (and with "show all", every paired device). Keeps the current selection.
fn refresh_choices(ui: &AppWindow) {
    let mut devices = if ui.get_show_all_devices() { winbt::paired_devices() } else { winbt::buds_candidates() };
    devices.sort_by_key(|d| (!p::looks_like_buds(&d.name), !d.connected));
    let selected = CHOICES.with(|c| c.borrow().get(ui.get_choice() as usize).map(|d| d.address));
    let want = selected.or(Some(current().address).filter(|a| *a != 0)).or_else(|| {
        devices.iter().find(|d| d.connected && p::looks_like_buds(&d.name)).map(|d| d.address)
    });
    let rows: Vec<BudsChoice> = devices
        .iter()
        .map(|d| {
            let link = if d.connected { "Connected to this PC" } else { "Paired, not connected" };
            let kind = if p::tested_name(&d.name) {
                "Tested"
            } else if p::looks_like_buds(&d.name) {
                "Not tested yet"
            } else {
                "Other Bluetooth device"
            };
            BudsChoice {
                name: if d.name.is_empty() { winbt::format_mac(d.address).into() } else { d.name.as_str().into() },
                detail: format!("{link} · {kind}").into(),
                connected: d.connected,
            }
        })
        .collect();
    let index = want.and_then(|a| devices.iter().position(|d| d.address == a)).map_or(-1, |i| i as i32);
    CHOICES.with(|c| *c.borrow_mut() = devices);
    ui.set_choices(model(rows));
    ui.set_choice(index);
}

fn set_choosing(ui: &AppWindow, s: &State) {
    let picking = PICKING.with(Cell::get);
    let on = picking || matches!(s.link, Link::Choose | Link::NoDevice);
    if on && !ui.get_choosing() {
        ui.set_choice(-1);
        refresh_choices(ui);
    }
    ui.set_choosing(on);
    ui.set_can_cancel_choose(picking && s.link != Link::Choose);
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

fn current() -> State {
    LAST.with(|l| l.borrow().clone().unwrap_or_default())
}

fn wear_text(w: Option<u8>) -> &'static str {
    match w {
        Some(0) => "In case",
        Some(1) | Some(3) => "Out of case", // no in-ear sensor on these buds
        _ => "",
    }
}

fn refresh_history(ui: &AppWindow) {
    let hours = HIST_HOURS.with(Cell::get);
    let span = hours * 3600;
    let samples = history::load(span);
    let (l, r) = (history::path(&samples, 0, span), history::path(&samples, 1, span));
    ui.set_hist_note(if l.is_empty() && r.is_empty() { "No history yet".into() } else { "".into() });
    ui.set_hist_left(l.into());
    ui.set_hist_right(r.into());
    ui.set_hist_hours(hours as i32);
}

fn with_tray(f: impl FnOnce(&Tray)) {
    TRAY.with(|t| {
        if let Some(t) = t.borrow().as_ref() {
            f(t)
        }
    });
}

/// Tray tooltip, menu state and low-battery alerts.
fn update_tray(s: &State) {
    let connected = s.link == Link::Connected;
    let levels: Vec<String> = ["L", "R", "Case"]
        .iter()
        .zip(s.battery)
        .filter_map(|(n, b)| b.map(|b| format!("{n} {}%{}", b.level, if b.charging { "+" } else { "" })))
        .collect();
    let name = if s.name.is_empty() { "Buds Control" } else { s.name.as_str() };
    let tip = if connected && !levels.is_empty() {
        format!("{name}\n{}", levels.join(" · "))
    } else {
        format!("{name}\nNot connected")
    };
    with_tray(|t| {
        t.set_tooltip(&tip);
        t.set_menu_state(MenuState { connected, anc: s.anc });
    });

    let mut alerted = LOW_ALERTED.with(Cell::get);
    for (i, side) in ["Left", "Right"].iter().enumerate() {
        let Some(b) = s.battery[i] else { continue };
        if b.charging || b.level > LOW_REARM {
            alerted[i] = false;
        } else if b.level <= LOW_BATTERY && !alerted[i] {
            alerted[i] = true;
            with_tray(|t| t.notify("Earbud battery low", &format!("{side} bud is at {}%", b.level)));
        }
    }
    LOW_ALERTED.with(|c| c.set(alerted));
}

/// Copy buds state into the window. Models are only rebuilt when their data changed,
/// so an open combo box or a slider being dragged is not disturbed.
fn apply(ui: &AppWindow, s: &State, prev: Option<&State>) {
    let changed = |f: fn(&State) -> String| prev.map_or(true, |o| f(o) != f(s));

    if !s.name.is_empty() {
        ui.set_device_name(s.name.as_str().into());
    }
    ui.set_link_text(
        match s.link {
            Link::Searching => "Looking for paired buds…",
            Link::Choose => "No buds chosen yet",
            Link::NoDevice => "Your buds aren't paired with this PC anymore",
            Link::Waiting => "Waiting for buds to connect to this PC…",
            Link::Connecting => "Connecting…",
            Link::Connected => "Connected",
        }
        .into(),
    );
    ui.set_link_tone(match s.link {
        Link::Connected => 1,
        Link::Connecting => 2,
        _ => 0,
    });
    ui.set_connected(s.link == Link::Connected);
    ui.set_show_connect(s.link == Link::Waiting);
    if !s.firmware.is_empty() {
        ui.set_footer(format!("Firmware {}", s.firmware).into());
    }
    ui.set_model_text(
        match s.product_id {
            Some(id) if p::tested_model(id).is_some() => format!("Model ID {id:06X} · tested"),
            Some(id) => format!("Model ID {id:06X} · not tested yet"),
            None => String::new(),
        }
        .into(),
    );
    ui.set_untested(s.product_id.is_some_and(|id| p::tested_model(id).is_none()));
    set_choosing(ui, s);

    if changed(|s| format!("{:?}{:?}", s.battery, s.wear)) {
        let cells = ["Left", "Right", "Case"]
            .iter()
            .enumerate()
            .map(|(i, label)| {
                let b = s.battery[i];
                let mut note = Vec::new();
                if b.is_some_and(|b| b.charging) {
                    note.push("Charging");
                }
                if i < 2 && !wear_text(s.wear[i]).is_empty() {
                    note.push(wear_text(s.wear[i]));
                }
                BatteryCell {
                    label: (*label).into(),
                    level: b.map_or(-1, |b| b.level as i32),
                    note: note.join(" · ").into(),
                }
            })
            .collect();
        ui.set_batteries(model(cells));
        if s.link == Link::Connected {
            RECORDER.with(|r| r.borrow_mut().record(&s.battery));
            refresh_history(ui);
        }
    }

    ui.set_anc(s.anc.map_or(-1, |a| a as i32));
    ui.set_cycle_off(s.anc_cycle & anc::OFF != 0);
    ui.set_cycle_trans(s.anc_cycle & anc::TRANSPARENCY != 0);
    ui.set_cycle_anc(s.anc_cycle & anc::ON != 0);
    ui.set_game(s.game_mode.unwrap_or(false));
    ui.set_dual(s.multipoint.unwrap_or(false));
    ui.set_dyn(s.dynamic_audio.unwrap_or(false));
    ui.set_boost(s.volume_boost.unwrap_or(false));
    ui.set_has_wind(s.wind_noise.is_some());
    ui.set_wind(s.wind_noise.unwrap_or(false));
    ui.set_eq(s.eq.map_or(-1, |e| e as i32));

    if changed(|s| format!("{:?}", s.dynamic)) {
        let rows = ["Low", "Mid", "High"]
            .iter()
            .zip(s.dynamic)
            .map(|(label, d)| {
                let d = d.unwrap_or(p::DynSlider { value: 0, lo: -5, hi: 5 });
                DynRow { label: (*label).into(), value: d.value as i32, lo: d.lo as i32, hi: d.hi as i32 }
            })
            .collect();
        ui.set_dyn_rows(model(rows));
    }

    if changed(|s| format!("{:?}", s.custom_eqs)) {
        let index = s.custom_eqs.iter().position(|e| e.active).unwrap_or(0);
        let eq = s.custom_eqs.get(index);
        ui.set_has_custom(eq.is_some());
        ui.set_custom_index(if eq.is_some() { index as i32 } else { -1 });
        ui.set_custom_names(model(s.custom_eqs.iter().map(|e| SharedString::from(e.name.as_str())).collect()));
        if let Some(eq) = eq {
            ui.set_custom_name(eq.name.as_str().into());
            ui.set_custom_edit_name(eq.name.as_str().into());
            ui.set_custom_lo(eq.lo as i32);
            ui.set_custom_hi(eq.hi as i32);
            ui.set_custom_gains(model(eq.gains.iter().map(|&g| g as i32).collect()));
        }
    }

    if changed(|s| format!("{:?}", s.gestures)) {
        let index = |side: u8, g: u16| {
            s.gestures
                .get(&(side, g))
                .and_then(|a| p::ACTIONS.iter().position(|(code, _)| code == a))
                .map_or(-1, |i| i as i32)
        };
        let rows = p::GESTURES
            .iter()
            .map(|&(g, label)| GestureRow {
                label: label.into(),
                left: index(p::SIDE_LEFT, g),
                right: index(p::SIDE_RIGHT, g),
            })
            .collect();
        ui.set_gestures(model(rows));
    }

    if changed(|s| format!("{:?}", s.devices)) {
        let rows = s
            .devices
            .iter()
            .map(|d| DeviceRow {
                name: d.name.as_str().into(),
                detail: format!("{} · {}", winbt::format_mac(d.mac), if d.connected { "connected" } else { "not connected" })
                    .into(),
                connected: d.connected,
                this_device: d.this_device,
            })
            .collect();
        ui.set_devices(model(rows));
    }

    update_tray(s);
    auto_pause_update(s);
}

fn confirm(title: &str, text: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, IDYES, MB_ICONWARNING, MB_YESNO};
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (t, m) = (w(title), w(text));
    unsafe { MessageBoxW(std::ptr::null_mut(), m.as_ptr(), t.as_ptr(), MB_YESNO | MB_ICONWARNING) == IDYES }
}

fn show_window(ui: &AppWindow) {
    let _ = ui.show();
    ui.window().set_minimized(false);
}

/// Ring the buds for a while (or stop), with a warning first since it is loud.
fn ring(ui: &AppWindow, client: &Client, timer: &Timer, on: bool) {
    if on && !confirm("Find my buds", "The buds will play a loud tone. Take them out of your ears first. Continue?") {
        return;
    }
    client.find_buds(on);
    ui.set_ringing(on);
    timer.stop();
    if on {
        let (c, w) = (client.clone(), ui.as_weak());
        timer.start(slint::TimerMode::SingleShot, Duration::from_secs(RING_SECONDS), move || {
            c.find_buds(false);
            if let Some(ui) = w.upgrade() {
                ui.set_ringing(false);
            }
        });
    }
}

fn main() -> Result<(), slint::PlatformError> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--uninstall") {
        installer::uninstall();
        return Ok(());
    }
    // Right after an in-app update, wait for the previous copy to exit before taking over.
    if let Some(pid) = args.iter().position(|a| a == "--after-update").and_then(|i| args.get(i + 1)?.parse().ok()) {
        updater::wait_for_previous(pid);
    }
    updater::cleanup_previous();
    // Started from Downloads etc.: offer to install or update the copy in Programs.
    if !args.iter().any(|a| a == "--after-update") {
        if let installer::Startup::Exit = installer::on_startup() {
            return Ok(());
        }
    }
    installer::refresh_registration();
    // A second launch (Start menu, search) just brings the running copy forward.
    if tray::signal_existing_instance() {
        return Ok(());
    }
    let start_hidden = std::env::args().any(|a| a == "--tray");

    let ui = AppWindow::new()?;
    ui.set_actions(model(p::ACTIONS.iter().map(|(_, l)| SharedString::from(*l)).collect()));
    ui.set_autostart(tray::autostart_enabled());
    ui.set_auto_pause(settings::get_bool("auto_pause", true));
    ui.set_resume_after_both(settings::get_bool("resume_after_both", false));
    apply(&ui, &State::default(), None);
    refresh_history(&ui);

    let weak = ui.as_weak();
    let client = Client::start(migrate_saved_buds(), move |state| {
        let weak = weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                LAST.with(|l| {
                    let prev = l.borrow_mut().replace(state.clone());
                    apply(&ui, &state, prev.as_ref());
                });
            }
        });
    });
    let ring_timer = Rc::new(Timer::default());

    // Tray: events arrive on the UI thread's message loop; defer the work to the event loop.
    let weak = ui.as_weak();
    let c = client.clone();
    let tray = Tray::create(move |ev| {
        let (weak, c) = (weak.clone(), c.clone());
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else { return };
            match ev {
                TrayEvent::Open => {
                    show_window(&ui);
                    c.refresh_controls();
                }
                TrayEvent::Anc(mode) => c.set_anc(mode),
                TrayEvent::FindBuds => {
                    show_window(&ui);
                    ui.invoke_find_buds(true);
                }
                TrayEvent::ToggleAutostart => {
                    let on = !tray::autostart_enabled();
                    tray::set_autostart(on);
                    ui.set_autostart(on);
                }
                TrayEvent::Quit => {
                    let _ = slint::quit_event_loop();
                }
            }
        });
    });
    let has_tray = tray.is_some();
    TRAY.with(|t| *t.borrow_mut() = tray);

    // Closing the window keeps the app running in the tray.
    ui.window().on_close_requested(move || {
        if has_tray { CloseRequestResponse::HideWindow } else {
            let _ = slint::quit_event_loop();
            CloseRequestResponse::HideWindow
        }
    });

    // The buds don't announce changes made with their own buttons, so re-read while the window is shown.
    let poll_timer = Timer::default();
    let (c, w) = (client.clone(), ui.as_weak());
    poll_timer.start(slint::TimerMode::Repeated, Duration::from_secs(15), move || {
        if w.upgrade().is_some_and(|ui| ui.window().is_visible()) {
            c.refresh_controls();
        }
    });

    // Refresh the history chart now and then, so the time axis moves even without new readings.
    let history_timer = Timer::default();
    let w = ui.as_weak();
    history_timer.start(slint::TimerMode::Repeated, Duration::from_secs(300), move || {
        if let Some(ui) = w.upgrade() {
            refresh_history(&ui);
        }
    });

    // Buds picker
    let w = ui.as_weak();
    ui.on_refresh_choices(move || {
        if let Some(ui) = w.upgrade() {
            refresh_choices(&ui);
        }
    });
    let choices_timer = Timer::default();
    let w = ui.as_weak();
    choices_timer.start(slint::TimerMode::Repeated, Duration::from_secs(3), move || {
        if let Some(ui) = w.upgrade().filter(|ui| ui.get_choosing() && ui.window().is_visible()) {
            refresh_choices(&ui);
        }
    });
    let w = ui.as_weak();
    ui.on_change_buds(move || {
        let Some(ui) = w.upgrade() else { return };
        PICKING.with(|p| p.set(true));
        set_choosing(&ui, &current());
    });
    let w = ui.as_weak();
    ui.on_cancel_choose(move || {
        let Some(ui) = w.upgrade() else { return };
        PICKING.with(|p| p.set(false));
        set_choosing(&ui, &current());
    });
    let (w, c) = (ui.as_weak(), client.clone());
    ui.on_choose(move |index| {
        let Some(ui) = w.upgrade() else { return };
        let Some(dev) = CHOICES.with(|c| c.borrow().get(index as usize).cloned()) else { return };
        settings::set_str("device", &format!("{:012X}", dev.address));
        PICKING.with(|p| p.set(false));
        ui.set_choosing(false);
        ui.set_report("".into());
        ui.set_report_status("".into());
        if dev.address != current().address {
            ui.set_device_name(dev.name.as_str().into());
            AUTO_PAUSE.with(|ap| *ap.borrow_mut() = AutoPause::default());
            c.select(dev.address);
        }
    });
    ui.on_open_bluetooth_settings(|| desktop::open("ms-settings:bluetooth"));

    // Device report for buds that aren't tested yet
    let (w, c) = (ui.as_weak(), client.clone());
    ui.on_make_report(move || {
        let Some(ui) = w.upgrade() else { return };
        if current().link != Link::Connected {
            return;
        }
        ui.set_report_busy(true);
        ui.set_report_status("Reading the buds. This takes up to a minute and changes nothing on them.".into());
        let rx = c.probe(report::requests());
        let w = ui.as_weak();
        std::thread::spawn(move || {
            let result = rx.recv_timeout(Duration::from_secs(120));
            let _ = slint::invoke_from_event_loop(move || {
                let Some(ui) = w.upgrade() else { return };
                ui.set_report_busy(false);
                let Ok(results) = result else {
                    ui.set_report_status("The buds disconnected before the report was done. Try again.".into());
                    return;
                };
                let s = current();
                let info = report::Info {
                    app: updater::CURRENT,
                    platform: "Windows",
                    name: &s.name,
                    firmware: &s.firmware,
                    product_id: s.product_id,
                };
                ui.set_report(report::format(&info, &results, s.address).into());
                ui.set_report_status("Done. Check it, then open a request and paste it in.".into());
            });
        });
    });
    let w = ui.as_weak();
    ui.on_copy_report(move || {
        let Some(ui) = w.upgrade() else { return };
        let ok = desktop::copy_text(&ui.get_report());
        ui.set_report_status(if ok { "Copied." } else { "Couldn't copy. Select the text and press Ctrl+C." }.into());
    });
    let w = ui.as_weak();
    ui.on_open_request(move || {
        let Some(ui) = w.upgrade() else { return };
        if desktop::copy_text(&ui.get_report()) {
            ui.set_report_status("The report is copied. Paste it into the request form on GitHub.".into());
        }
        desktop::open(ISSUE_URL);
    });
    ui.on_open_guide(|| desktop::open(GUIDE_URL));

    let c = client.clone();
    let w = ui.as_weak();
    ui.on_connect_clicked(move || {
        c.connect_now();
        if let Some(ui) = w.upgrade() {
            ui.set_footer("Connecting… (this takes the buds over from another device)".into());
        }
    });
    let c = client.clone();
    ui.on_set_anc(move |mode| c.set_anc(mode as u8));
    let c = client.clone();
    let w = ui.as_weak();
    ui.on_set_cycle(move |off, trans, on| {
        let mask = (off as u8 * anc::OFF) | (trans as u8 * anc::TRANSPARENCY) | (on as u8 * anc::ON);
        if mask.count_ones() < 2 {
            if let Some(ui) = w.upgrade() {
                ui.set_footer("Pick at least two modes for press and hold.".into());
                apply(&ui, &current(), None);
            }
            return;
        }
        c.set_anc_cycle(mask);
    });
    let c = client.clone();
    ui.on_set_game(move |on| c.set_misc(misc::GAME_MODE, on));
    let c = client.clone();
    ui.on_set_dual(move |on| c.set_misc(misc::MULTIPOINT, on));
    let c = client.clone();
    ui.on_set_wind(move |on| c.set_misc(misc::WIND_NOISE, on));
    let c = client.clone();
    ui.on_set_dyn(move |on| c.set_misc(misc::DYNAMIC_AUDIO, on));
    let c = client.clone();
    ui.on_set_dyn_band(move |band, value| c.set_dynamic_band(band as u8, value as i8));
    ui.on_set_autostart(|on| tray::set_autostart(on));
    ui.on_set_auto_pause(|on| settings::set_bool("auto_pause", on));

    // Updates: only when asked (no background network use).
    ui.set_app_version(updater::CURRENT.into());
    let w = ui.as_weak();
    ui.on_check_update(move || {
        let Some(ui) = w.upgrade() else { return };
        ui.set_update_busy(true);
        ui.set_update_status("Checking…".into());
        let w = ui.as_weak();
        std::thread::spawn(move || {
            let result = updater::check();
            let _ = slint::invoke_from_event_loop(move || {
                let Some(ui) = w.upgrade() else { return };
                ui.set_update_busy(false);
                match result {
                    Ok(v) if updater::is_newer(&v, updater::CURRENT) => {
                        ui.set_update_available(v.as_str().into());
                        ui.set_update_status(format!("Version {v} is available.").into());
                    }
                    Ok(_) => ui.set_update_status("You're up to date.".into()),
                    Err(e) => ui.set_update_status(format!("Couldn't check for updates: {e}.").into()),
                }
            });
        });
    });
    let (w, c) = (ui.as_weak(), client.clone());
    ui.on_install_update(move || {
        let Some(ui) = w.upgrade() else { return };
        let version = ui.get_update_available().to_string();
        ui.set_update_busy(true);
        ui.set_update_status(format!("Downloading {version}…").into());
        let (w, c) = (ui.as_weak(), c.clone());
        std::thread::spawn(move || {
            let result = updater::download_and_install(&version);
            let _ = slint::invoke_from_event_loop(move || {
                let Some(ui) = w.upgrade() else { return };
                match result {
                    Ok(exe) => {
                        ui.set_update_status("Restarting…".into());
                        let pid = std::process::id().to_string();
                        let mut cmd = std::process::Command::new(exe);
                        cmd.args(["--after-update", &pid]);
                        if !ui.window().is_visible() {
                            cmd.arg("--tray");
                        }
                        if cmd.spawn().is_ok() {
                            c.stop();
                            let _ = slint::quit_event_loop();
                        } else {
                            ui.set_update_busy(false);
                            ui.set_update_status("Updated. Restart Buds Control to use the new version.".into());
                        }
                    }
                    Err(e) => {
                        ui.set_update_busy(false);
                        ui.set_update_status(format!("Update failed: {e}.").into());
                    }
                }
            });
        });
    });
    ui.on_set_resume_after_both(|on| settings::set_bool("resume_after_both", on));
    let w = ui.as_weak();
    ui.on_set_hist_hours(move |hours| {
        HIST_HOURS.with(|h| h.set(hours.max(1) as u64));
        if let Some(ui) = w.upgrade() {
            refresh_history(&ui);
        }
    });
    let c = client.clone();
    let w = ui.as_weak();
    let t = ring_timer.clone();
    ui.on_find_buds(move |on| {
        if let Some(ui) = w.upgrade() {
            ring(&ui, &c, &t, on);
        }
    });
    let c = client.clone();
    let w = ui.as_weak();
    ui.on_set_boost(move |on| {
        if on && !confirm("Volume enhancer", "Listening at high volume can damage your hearing. Turn it on anyway?") {
            if let Some(ui) = w.upgrade() {
                ui.set_boost(false);
            }
            return;
        }
        c.set_volume_boost(on);
    });
    let c = client.clone();
    let w = ui.as_weak();
    ui.on_set_eq(move |code| {
        if code as u8 == p::EQ_CUSTOM {
            let s = current();
            match s.custom_eqs.iter().find(|e| e.active).or(s.custom_eqs.first()) {
                Some(eq) => c.set_custom_eq(eq, &eq.gains),
                None => {
                    if let Some(ui) = w.upgrade() {
                        ui.set_eq(code);
                        ui.set_footer("No custom EQ yet. Type a name and press New.".into());
                    }
                }
            }
            return;
        }
        c.set_eq(code as u8);
    });
    let c = client.clone();
    ui.on_custom_select(move |index| {
        if let Some(eq) = current().custom_eqs.get(index as usize) {
            c.set_custom_eq(eq, &eq.gains);
        }
    });
    let c = client.clone();
    ui.on_custom_new(move |name| {
        let s = current();
        let name = if name.trim().is_empty() { format!("Custom{}", s.custom_eqs.len() + 1) } else { name.trim().to_string() };
        c.add_custom_eq(&name, &[0; 6]);
    });
    let c = client.clone();
    ui.on_custom_rename(move |name| {
        let s = current();
        if let Some(eq) = s.custom_eqs.iter().find(|e| e.active).or(s.custom_eqs.first()) {
            if !name.trim().is_empty() {
                c.rename_custom_eq(eq, name.trim());
            }
        }
    });
    let c = client.clone();
    ui.on_custom_delete(move || {
        let s = current();
        if let Some(eq) = s.custom_eqs.iter().find(|e| e.active).or(s.custom_eqs.first()) {
            if confirm("Delete custom EQ", &format!("Delete \"{}\" from the buds?", eq.name)) {
                c.delete_custom_eq(eq);
            }
        }
    });
    let c = client.clone();
    ui.on_set_custom_gain(move |index, value| {
        let s = current();
        if let Some(eq) = s.custom_eqs.iter().find(|e| e.active).or(s.custom_eqs.first()) {
            let mut gains = eq.gains.clone();
            if let Some(g) = gains.get_mut(index as usize) {
                *g = value as i8;
            }
            c.set_custom_eq(eq, &gains);
        }
    });
    let c = client.clone();
    ui.on_set_gesture(move |side, row, action| {
        let (Some(&(gesture, _)), Some(&(code, _))) = (p::GESTURES.get(row as usize), p::ACTIONS.get(action as usize))
        else {
            return;
        };
        c.set_gesture(if side == 0 { p::SIDE_LEFT } else { p::SIDE_RIGHT }, gesture, code);
    });

    if !start_hidden || !has_tray {
        ui.show()?;
    }
    let result = slint::run_event_loop_until_quit();
    client.stop();
    TRAY.with(|t| t.borrow_mut().take()); // removes the tray icon
    result
}
