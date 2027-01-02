#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! The window. `battery-manager --demo` shows it with a pretend charger, `--record` is the recorder without a window,
//! `--at-login [off]` lets it start with every login, `--driver` gets the driver for the charger's cable on Windows.
mod broker;
mod demo;
mod draw;
mod due;
mod fleet;
mod forms;
mod home;
mod newer;
mod outlook;
mod pages;
mod phone;
mod service;
mod sets;
mod stickers;
#[cfg(test)]
mod tests;
mod work;

use battery_core::driver;
use battery_core::store::{Battery, Later, Model, Session};
use eframe::egui;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Charger,
    Batteries,
    Fleet,
    History,
    Settings,
}

/// What the lists show, read again only when something has changed.
#[derive(Default)]
pub struct Data {
    version: u64,
    models: Vec<Model>,
    batteries: Vec<Battery>,
    by_id: HashMap<String, usize>,
    capacities: HashMap<String, f64>,
    past: outlook::Past,
    due: due::Due,
    /// What was in the chargers of other computers in the last day.
    elsewhere: Vec<Session>,
    /// What another computer knows better about this computer's charger.
    later: Option<Later>,
    sessions: Vec<Session>,
    removed: Vec<Session>,
    conflicts: Vec<(Battery, Battery)>,
    scan: Option<(i64, f64, String, String)>,
    folder: String,
    dates: draw::Dates,
    /// Remind that no phone is paired; until somebody says that it stays that way.
    ask_phone: bool,
    /// The versions of program and app whose note was closed.
    versions: String,
    /// A newer release than this program, if its note isn't closed.
    newer: Option<[u32; 3]>,
    /// Nobody has decided yet whether the recorder starts at login.
    ask_login: bool,
}

impl Data {
    pub fn battery(&self, id: Option<&str>) -> Option<&Battery> {
        self.batteries.get(*self.by_id.get(id?)?)
    }
}

/// What is open: a step for the mouse's buttons back and forward.
#[derive(Clone, PartialEq, Eq)]
struct Place {
    page: Page,
    battery: Option<String>,
    chosen: Vec<String>,
}

pub struct App {
    shared: Arc<work::Shared>,
    data: Data,
    page: Page,
    /// The battery whose life is shown, instead of the list.
    battery: Option<String>,
    /// The charges whose curves are shown. In the charger there can be several, one below the other.
    chosen: Vec<String>,
    curves: Vec<draw::Curves>,
    here: Place,
    back: Vec<Place>,
    forward: Vec<Place>,
    /// The lists that are sorted by another column than usual, `true`: the largest first.
    order: HashMap<&'static str, (usize, bool)>,
    /// The widths of columns that were changed with the mouse: list, title, width.
    widths: HashMap<String, HashMap<String, f32>>,
    widths_changed: bool,
    filter: pages::Filter,
    /// The batteries that are ticked in the list, to change them together. They stay ticked while something else is looked for.
    ticked: BTreeSet<String>,
    /// The last one that was ticked: Shift ticks all from there.
    ticked_last: Option<String>,
    /// Where the page begins, also if that is out of sight, and how high the window shows it.
    sheet: (f32, f32),
    /// Just taken out of the history: can be undone until the page is left.
    undo: Option<Session>,
    /// The history shows what was removed.
    show_removed: bool,
    find: String,
    form: forms::Form,
    /// Does the recorder start at login?
    at_login: bool,
    /// Entering the MQTT broker.
    broker: Option<pages::BrokerForm>,
    /// The driver of the charger's cable is being installed; the thread says how it went.
    driver: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    /// The last thing that didn't work.
    problem: Option<String>,
}

impl App {
    pub fn new(shared: Arc<work::Shared>) -> App {
        let widths = shared.store().setting("columns").ok().flatten().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        App {
            at_login: service::at_login(),
            broker: None,
            shared,
            data: Data::default(),
            page: Page::Charger,
            battery: None,
            chosen: Vec::new(),
            curves: Vec::new(),
            here: Place { page: Page::Charger, battery: None, chosen: Vec::new() },
            back: Vec::new(),
            forward: Vec::new(),
            order: HashMap::new(),
            widths,
            widths_changed: false,
            filter: Default::default(),
            ticked: BTreeSet::new(),
            ticked_last: None,
            sheet: (0.0, 0.0),
            undo: None,
            show_removed: false,
            find: String::new(),
            form: forms::Form::None,
            driver: None,
            problem: None,
        }
    }

    fn read(&mut self) {
        let version = self.shared.version();
        if self.data.version == version {
            return;
        }
        let s = self.shared.store();
        let all = || -> battery_core::store::Result<Data> {
            let batteries = s.batteries()?;
            let sessions = s.sessions(None)?;
            Ok(Data {
                version,
                by_id: batteries.iter().enumerate().map(|(i, b)| (b.id.clone(), i)).collect(),
                batteries,
                models: s.models()?,
                capacities: s.capacities()?,
                past: outlook::past(&sessions),
                due: due::Due::new(s.setting("again")?.as_deref(), &sessions),
                elsewhere: s.elsewhere(work::now() - 86400.0)?,
                later: s.later()?,
                sessions,
                removed: s.removed()?,
                conflicts: s.conflicts()?,
                scan: s.open_scan()?,
                folder: s.setting("folder")?.unwrap_or_default(),
                dates: draw::Dates::named(&s.setting("dates")?.unwrap_or_default()),
                ask_phone: s.setting("phone")?.is_none(),
                versions: s.setting("versions")?.unwrap_or_default(),
                newer: {
                    let closed = s.setting(newer::CLOSED)?.and_then(|t| newer::release(&t));
                    newer::known(&s).filter(|n| *n > battery_core::pair::Version::own().release && closed.is_none_or(|c| *n > c))
                },
                ask_login: s.setting("login")?.is_none(),
            })
        };
        match all() {
            Ok(d) => self.data = d,
            Err(e) => {
                self.problem = Some(format!("The history can't be read: {e}"));
                self.data.version = version;
            }
        }
    }

    /// Does something with the store and shows what went wrong.
    fn act<T>(&mut self, f: impl FnOnce(&mut battery_core::store::Store) -> battery_core::store::Result<T>) -> Option<T> {
        let r = f(&mut self.shared.store());
        self.shared.touch();
        match r {
            Ok(x) => {
                self.problem = None;
                Some(x)
            }
            Err(e) => {
                self.problem = Some(e.to_string());
                None
            }
        }
    }

    fn go(&mut self, page: Page) {
        (self.page, self.battery) = (page, None);
        self.chosen.clear();
        (self.undo, self.show_removed) = (None, false);
    }

    /// Remembers what was open before, if that has changed.
    fn step(&mut self) {
        // what was removed can be looked at, but isn't a place to go back to
        let chosen = self.chosen.iter().filter(|id| self.data.sessions.iter().any(|s| s.id == **id)).cloned().collect();
        let now = Place { page: self.page, battery: self.battery.clone(), chosen };
        if now == self.here {
            return;
        }
        let before = std::mem::replace(&mut self.here, now);
        // another slot's curves are no step, but they are open again after coming back
        if (before.page, &before.battery) != (self.page, &self.battery) || self.page != Page::Charger || self.battery.is_some() {
            self.back.push(before);
            self.forward.clear();
        }
    }

    /// The buttons on the side of a mouse, and Alt with the arrows. Not with a form open: it would be lost.
    fn travel(&mut self, ui: &egui::Ui) {
        use egui::{Key, Modifiers, PointerButton};
        if !matches!(self.form, forms::Form::None) {
            return;
        }
        let [back, forward] = [(PointerButton::Extra1, Key::ArrowLeft), (PointerButton::Extra2, Key::ArrowRight)]
            .map(|(b, k)| ui.input_mut(|i| i.pointer.button_pressed(b) | i.consume_key(Modifiers::ALT, k)));
        if back == forward {
            return;
        }
        let (from, to) = if back { (&mut self.back, &mut self.forward) } else { (&mut self.forward, &mut self.back) };
        while let Some(mut p) = from.pop() {
            // deleted in the meantime
            let some = !p.chosen.is_empty();
            p.chosen.retain(|id| self.data.sessions.iter().any(|s| s.id == *id));
            let gone = p.battery.as_ref().is_some_and(|id| !self.data.by_id.contains_key(id)) || (some && p.chosen.is_empty());
            if gone || p == self.here {
                continue;
            }
            to.push(std::mem::replace(&mut self.here, p.clone()));
            self.go(p.page);
            (self.battery, self.chosen) = (p.battery, p.chosen);
            return;
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        self.read();
        self.travel(ui);
        egui::Panel::top("top")
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(ui.visuals().panel_fill).inner_margin(egui::Margin::symmetric(20, 12)))
            .show(ui, |ui| self.top(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(ui.visuals().panel_fill).inner_margin(egui::Margin { left: 20, right: 8, top: 14, bottom: 0 }))
            .show(ui, |ui| {
                let high = ui.available_height();
                egui::ScrollArea::vertical().id_salt((self.page as u8, self.battery.is_some())).auto_shrink([false, false]).show(
                    ui,
                    |ui| {
                        self.sheet = (ui.max_rect().top(), high - 20.0);
                        egui::Frame::new().inner_margin(egui::Margin { left: 0, right: 12, top: 0, bottom: 20 }).show(ui, |ui| {
                            self.notes(ui);
                            match (self.page, self.battery.clone()) {
                                (_, Some(id)) => self.one_battery(ui, &id),
                                (Page::Charger, _) => self.charger(ui),
                                (Page::Batteries, _) => self.batteries(ui),
                                (Page::Fleet, _) => self.fleet(ui),
                                (Page::History, _) => self.history(ui),
                                (Page::Settings, _) => self.settings(ui),
                            }
                        });
                    },
                );
            });
        self.forms(ui);
        self.step();
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        App::ui(self, ui);
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let demo = std::env::args().any(|a| a == "--demo");
    let dir: Option<PathBuf> = if demo {
        None
    } else {
        Some(directories::ProjectDirs::from("", "", "battery-manager").ok_or("no home folder")?.data_dir().into())
    };
    // for installers
    if let Some(i) = std::env::args().position(|a| a == "--at-login") {
        return Ok(service::set_at_login(std::env::args().nth(i + 1).as_deref() != Some("off"))?);
    }
    // for the installer: does nothing if the cable isn't there or has its driver
    if std::env::args().any(|a| a == "--driver") {
        return if driver::missing() { Ok(driver::install()?) } else { Ok(()) };
    }
    if std::env::args().any(|a| a == "--driver-as-admin") {
        std::process::exit(driver::install_as_admin());
    }
    if std::env::args().any(|a| a == "--record") {
        return work::record(dir.ok_or("not in the demo")?).map_err(|e| e as Box<dyn std::error::Error>);
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Battery manager")
            .with_app_id("battery-manager")
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../icon.png"))?)
            .with_inner_size([1100.0, 780.0])
            .with_min_inner_size([800.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        "battery-manager",
        options,
        Box::new(move |cc| {
            draw::style(&cc.egui_ctx);
            Ok(Box::new(App::new(work::start(dir, cc.egui_ctx.clone()).map_err(|e| e as Box<dyn std::error::Error + Send + Sync>)?)))
        }),
    )?;
    Ok(())
}
