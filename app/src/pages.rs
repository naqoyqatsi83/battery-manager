//! What is on the pages.
use crate::broker::{Broker, Config, Problem};
use crate::draw::{self, BLUE, GREEN, ORANGE, RED, bar, card, dim, duration, health, strong_button};
use crate::forms::Form;
use crate::outlook::{before, hint, hurried, look, outlook};
use crate::{App, Data, Page, due, newer};
use battery_core::charger::{SLOTS, Slot, State, settings};
use battery_core::pair::Version;
use battery_core::port::Cable;
use battery_core::store::{Battery, SIZES, Session, warning};
use eframe::egui::{self, Align, Color32, Layout, RichText, Sense, Ui, pos2, vec2};
use egui_extras::{Column, TableBuilder};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::mpsc::{Receiver, TryRecvError};

/// Height of a slot's card, inside.
const CARD: f32 = 192.0;
const DRIVER_PAGE: &str = "https://www.silabs.com/software-and-tools/usb-to-uart-bridge-vcp-drivers";

pub fn label(b: &Battery) -> String {
    format!("{} {}", b.model.vendor, b.model.name).trim().to_string()
}

pub fn tech(t: &str) -> &str {
    match t {
        "NiMH LSD" => "NiMH, ready to use",
        "Li-ion" => "Li-ion 1.5 V (USB)",
        t => t,
    }
}

pub fn end(s: &Session) -> (&'static str, Option<Color32>) {
    match (s.error, &*s.mode, s.ended) {
        (true, _, _) => ("refused", Some(RED)),
        (_, "Ready", None) => ("finished, still in", Some(GREEN)),
        (_, "Ready", _) => ("finished", Some(GREEN)),
        (_, _, None) => ("still in", Some(BLUE)),
        _ => ("taken out early", None),
    }
}

impl App {
    fn home_assistant(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new(
                "Shows there what is in the charger and how good the batteries are, by an MQTT broker. The program doesn't need it, and without it nothing is missing here.",
            )
            .color(dim(ui)),
        );
        let file = self.shared.broker_file();
        let Some(mut f) = self.broker.take() else {
            let set = file.as_deref().and_then(Config::load);
            if let Some(c) = &set {
                let (text, color) = match self.shared.live().broker.clone() {
                    Some(Ok(_)) => (format!("connected with {}", c.host), GREEN),
                    Some(Err(e)) => (format!("{}: {e}", c.host), ORANGE),
                    None => (format!("connecting with {} ...", c.host), dim(ui)),
                };
                ui.label(RichText::new(text).color(color));
            }
            ui.horizontal(|ui| {
                if ui.button(if set.is_some() { "Change" } else { "Set up" }).clicked() {
                    self.broker = Some(BrokerForm::new(set.clone()));
                }
                if set.is_some()
                    && ui.button("Switch off").on_hover_text("The entities go away there, too").clicked()
                    && let Some(Err(e)) = file.as_deref().map(std::fs::remove_file)
                {
                    self.problem = Some(format!("It can't be switched off: {e}"));
                }
            });
            return;
        };
        let (mut done, mut again) = (false, false);
        match f.trying.as_ref().map(Receiver::try_recv) {
            Some(Ok(r)) => {
                f.trying = None;
                match r {
                    Ok(()) => match file.as_deref().map(|p| f.to.save(p)) {
                        Some(Ok(())) => done = true,
                        Some(Err(e)) => f.wrong = Some(format!("it can't be kept: {e}")),
                        None => f.wrong = Some("it works, but nothing is kept in the demo".into()),
                    },
                    Err(Problem::Unknown(print)) => f.unknown = Some(print),
                    Err(e) => f.wrong = Some(e.to_string()),
                }
            }
            Some(Err(TryRecvError::Disconnected)) => f.trying = None,
            _ => {}
        }
        egui::Grid::new("broker").num_columns(2).spacing(vec2(18.0, 8.0)).show(ui, |ui| {
            let field = |text: &mut String, width: f32, hidden: bool, ui: &mut Ui| {
                ui.add(egui::TextEdit::singleline(text).desired_width(width).margin(vec2(10.0, 6.0)).password(hidden).char_limit(200));
            };
            ui.label("Address");
            field(&mut f.to.host, 260.0, false, ui);
            ui.end_row();
            ui.label("Port");
            ui.horizontal(|ui| {
                field(&mut f.port, 70.0, false, ui);
                if ui.checkbox(&mut f.to.tls, "encrypted").changed() {
                    // the usual ones, if it was the other usual one
                    f.port = match (f.to.tls, f.port.trim()) {
                        (true, "1883") => "8883".into(),
                        (false, "8883") => "1883".into(),
                        (_, p) => p.into(),
                    };
                }
            });
            ui.end_row();
            ui.label("User");
            field(&mut f.to.user, 260.0, false, ui);
            ui.end_row();
            ui.label("Password");
            field(&mut f.to.password, 260.0, true, ui);
            ui.end_row();
        });
        if !f.to.tls {
            ui.label(RichText::new("Without encryption everybody in the network can read the password.").color(ORANGE));
        }
        if let Some(print) = &f.unknown {
            let text = if f.to.pin.is_empty() {
                "Nobody vouches for the broker's certificate. That is normal for one that was made at home. Is this its SHA-256 fingerprint?"
            } else {
                "The broker has ANOTHER certificate than the one you trusted. Only go on if you know why. Its SHA-256 fingerprint now:"
            };
            ui.label(RichText::new(text).color(ORANGE));
            ui.label(RichText::new(print).monospace().small());
            if ui.button("Yes, trust it").clicked() {
                f.to.pin = print.clone();
                again = true;
            }
        }
        if let Some(why) = &f.wrong {
            ui.label(RichText::new(format!("It doesn't work: {why}.")).color(RED));
        }
        ui.horizontal(|ui| {
            if f.trying.is_some() {
                ui.spinner();
            } else if f.unknown.is_none() && ui.add(strong_button("Connect")).clicked() {
                again = true;
            }
            done |= ui.button("Cancel").clicked();
        });
        if again {
            f.connect(ui.ctx());
        }
        if !done {
            self.broker = Some(f);
        }
    }

    pub fn top(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (page, name) in [
                (Page::Charger, "Charger"),
                (Page::Batteries, "Batteries"),
                (Page::Fleet, "Fleet"),
                (Page::History, "History"),
                (Page::Settings, "Settings"),
            ] {
                let on = self.page == page;
                let text = RichText::new(name).size(17.0);
                let b = ui.add(egui::Button::new(if on { text } else { text.color(dim(ui)) }).frame_when_inactive(false));
                if on {
                    let r = b.rect;
                    ui.painter().rect_filled(
                        egui::Rect::from_min_max(pos2(r.left() + 12.0, r.bottom() + 1.0), pos2(r.right() - 12.0, r.bottom() + 4.0)),
                        2,
                        BLUE,
                    );
                }
                if b.clicked() {
                    self.go(page);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (text, color) = self.status(ui);
                ui.label(RichText::new(text).color(color));
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 5.0, color);
                // the other half: without the phone nobody tells which battery is recorded
                let (paired, known) = {
                    let l = self.shared.live();
                    (l.phone.paired, l.recording())
                };
                let connected = self.shared.live().phone.connected;
                if known {
                    ui.add_space(8.0);
                    let color = if paired { GREEN } else { ORANGE };
                    let text = match (connected, paired) {
                        (true, _) => "phone connected",
                        (_, true) => "phone paired",
                        _ => "no phone",
                    };
                    if ui
                        .add(egui::Label::new(RichText::new(text).color(color)).sense(Sense::click()))
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.go(Page::Settings);
                    }
                    let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 5.0, color);
                }
            });
        });
    }

    fn status(&self, ui: &Ui) -> (String, Color32) {
        let l = self.shared.live();
        if !l.recording() {
            return ("nothing is recorded, the recorder is starting ...".into(), RED);
        }
        let quiet = l.at.map_or(f64::MAX, |t| crate::work::now() - t);
        if let (Some(s), true) = (&l.state, quiet < 6.0) {
            return if s.hot { ("too hot, the charger is waiting".into(), RED) } else { (format!("recording, {}", s.chemistry), GREEN) };
        }
        let busy = self.inside_since(l.at).values().any(|s| !matches!(&*s.mode, "Ready" | "Error"));
        let later = crate::work::newer(self.data.later.as_ref(), l.at).map(|x| x.0);
        let there = if later.is_some() { " by another computer" } else { "" };
        match (&l.cable, later.or(l.at)) {
            (Some(Cable::Refused(why)), _) => (format!("no access to the charger: {why}"), RED),
            (Some(Cable::NoDriver), _) => ("Windows has no driver for the charger's USB cable".into(), RED),
            (Some(Cable::None) | None, _) => ("the charger's USB cable is not connected".into(), ORANGE),
            (_, Some(t)) if busy => (format!("silent in the middle of its work, last heard {}{there}", self.data.dates.when(t)), RED),
            (_, Some(t)) => (format!("the charger sleeps, last heard {}{there}", self.data.dates.when(t)), dim(ui)),
            (_, None) => ("waiting for the charger".into(), dim(ui)),
        }
    }

    /// Things that need a person, on every page.
    pub fn notes(&mut self, ui: &mut Ui) {
        if let Some(p) = self.problem.clone().filter(|_| matches!(self.form, Form::None)) {
            note(ui, RED, &p, |ui| {
                if ui.button("OK").clicked() {
                    self.problem = None
                }
            });
        }
        self.driver_note(ui);
        if let Some(x) = self.undo.clone() {
            note(ui, dim(ui), &format!("The charge of {} was removed.", self.data.dates.when(x.started)), |ui| {
                if ui.button("Undo").clicked() && self.act(|s| s.remove_session(&x.id, false)).is_some() {
                    self.undo = None;
                }
            });
        }
        if let Some((id, time, numbers, problem)) = self.data.scan.clone() {
            let text = format!(
                "The scan of {} ({}) doesn't fit: {problem}. Scan again, or choose the batteries by hand.",
                self.data.dates.when(time),
                numbers.replace(' ', ", ")
            );
            note(ui, ORANGE, &text, |ui| {
                if ui.button("OK").clicked() {
                    self.act(|s| s.dismiss_scan(id));
                }
            });
        }
        let no_phone = {
            let l = self.shared.live();
            l.recording() && !l.phone.paired && l.phone.offer.is_none()
        };
        if self.data.ask_login && !self.at_login && self.shared.kept() {
            note(
                ui,
                BLUE,
                "Shall the recorder start by itself with every login? Without it, charges are only recorded after this window was opened once.",
                |ui| {
                    if ui.add(strong_button("Yes, always record")).clicked() {
                        self.log_in(true);
                    }
                    if ui.button("No").clicked() {
                        self.act(|s| s.set("login", "no"));
                    }
                },
            );
        }
        if no_phone && self.data.ask_phone && self.page != Page::Settings {
            note(
                ui,
                ORANGE,
                "No phone is paired yet, so this is only half of it: the charger is recorded, but not which battery is in which slot. The app reads that from stickers on the batteries. Without it, choose them by hand.",
                |ui| {
                    if ui.add(strong_button("Pair a phone")).clicked() {
                        self.go(Page::Settings);
                    }
                    if ui.button("I do it by hand").clicked() {
                        self.act(|s| s.set("phone", "no"));
                    }
                },
            );
        }
        self.versions_note(ui);
        self.newer_note(ui);
        for (a, b) in self.data.conflicts.clone() {
            let text =
                format!("Two batteries have the number {}: {} and {}. They were added on different computers.", a.no, label(&a), label(&b));
            note(ui, ORANGE, &text, |ui| {
                for x in [&a, &b] {
                    if ui.button(format!("Renumber the {}", label(x))).clicked() {
                        self.form = Form::edit(x);
                    }
                }
            });
        }
    }

    /// The app and the program belong together: with only one of them new, some things are silently missing.
    fn versions_note(&mut self, ui: &mut Ui) {
        let (own, app) = (Version::own(), self.shared.live().phone.clone());
        let Some(app) = app.version.filter(|v| app.paired && *v != own) else { return };
        // closed: until one of them is another one
        let both = format!("{own}, {app}");
        if self.data.versions == both {
            return;
        }
        let busy = self.inside().values().any(|s| !matches!(&*s.mode, "Ready" | "Error"));
        let text = match (app < own, busy) {
            (true, _) => {
                "The app on the phone is older than this program. Install the app that belongs to it, or some things are missing there."
            }
            (_, true) => {
                "This program is older than the app on the phone. Install the newer one, but wait until the batteries are finished."
            }
            _ => "This program is older than the app on the phone. Install the newer one.",
        };
        note(ui, ORANGE, text, |ui| {
            if ui.button("OK").clicked() {
                self.act(|s| s.set("versions", &both));
            }
        });
    }

    /// Closed: until there is a still newer one.
    fn newer_note(&mut self, ui: &mut Ui) {
        let Some(r) = self.data.newer else { return };
        // an update takes some seconds of the recording, and there is one time when they count
        let measuring = self.inside().values().any(|s| s.mode == "Discharging");
        let wait = if measuring { " Better wait until nothing is discharging: then the capacity is measured." } else { "" };
        let text = format!("Version {} is out. You have {}.{wait}", newer::text(r), newer::text(Version::own().release));
        note(ui, BLUE, &text, |ui| {
            if ui.add(strong_button("What is new, and the files")).clicked()
                && let Err(e) = crate::service::show(std::path::Path::new(&newer::page(r)))
            {
                self.problem = Some(format!("The browser can't be opened: {e}"));
            }
            if ui.button("Close").on_hover_text("Until there is a still newer one").clicked() {
                self.act(|s| s.set(newer::CLOSED, &newer::text(r)));
            }
        });
    }

    /// Windows doesn't know the charger's cable yet.
    fn driver_note(&mut self, ui: &mut Ui) {
        if let Some(r) = &self.driver {
            match r.try_recv() {
                Err(TryRecvError::Empty) => {
                    note(
                        ui,
                        BLUE,
                        "Windows Update is installing the driver for the charger's USB cable. This can take a few minutes ...",
                        |ui| {
                            ui.spinner();
                        },
                    );
                    return;
                }
                Ok(Err(e)) => self.problem = Some(format!("The driver could not be installed: {e}.")),
                Ok(Ok(())) | Err(TryRecvError::Disconnected) => {}
            }
            self.driver = None;
        }
        if !matches!(self.shared.live().cable, Some(Cable::NoDriver)) {
            return;
        }
        let text =
            "The charger's USB cable is connected, but Windows has no driver for it. Windows Update has it; an administrator has to agree.";
        note(ui, RED, text, |ui| {
            if ui.add(strong_button("Install the driver")).clicked() {
                let (tell, hear) = std::sync::mpsc::channel();
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let _ = tell.send(battery_core::driver::install());
                    ctx.request_repaint();
                });
                (self.driver, self.problem) = (Some(hear), None);
            }
            if ui.button("Get it from Silicon Labs").clicked()
                && let Err(e) = crate::service::show(std::path::Path::new(DRIVER_PAGE))
            {
                self.problem = Some(format!("The browser can't be opened: {e}"));
            }
        });
    }

    fn log_in(&mut self, on: bool) {
        match crate::service::set_at_login(on) {
            Ok(()) => {
                self.at_login = on;
                self.act(|s| s.set("login", if on { "yes" } else { "no" }));
            }
            Err(e) => self.problem = Some(format!("That didn't work: {e}")),
        }
    }

    /// What the charger has said last, and whether that is how it is now.
    fn heard(&self) -> (Option<State>, bool) {
        let l = self.shared.live();
        (l.state.clone(), l.at.is_some_and(|t| crate::work::now() - t < 6.0))
    }

    /// What is in the charger, as far as anybody knows: another computer may have heard it after this one did.
    fn inside(&self) -> BTreeMap<String, Session> {
        let at = self.shared.live().at;
        self.inside_since(at)
    }

    /// For those who hold `live` already. `at`: when this computer has heard the charger.
    fn inside_since(&self, at: Option<f64>) -> BTreeMap<String, Session> {
        match crate::work::newer(self.data.later.as_ref(), at) {
            Some((_, slots)) => slots.clone(),
            None => self.shared.store().open_sessions().clone(),
        }
    }

    // ---- charger ----

    pub fn charger(&mut self, ui: &mut Ui) {
        let (state, fresh) = self.heard();
        let open = self.inside();
        // as on the charger: 1 to 4 on top, A and B below, and its display between them
        let gap = 12.0;
        let unit = (ui.available_width() - 3.0 * gap) / 4.0;
        let chemistry = state.as_ref().map_or("NiMH", |s| s.chemistry);
        let live = |i: usize| state.as_ref().filter(|_| fresh).and_then(|s| s.slots.get(i));
        ui.spacing_mut().item_spacing.y = gap;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (i, name) in SLOTS[..4].iter().enumerate() {
                self.slot(ui, name, unit, live(i), open.get(*name), chemistry);
            }
        });
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            self.slot(ui, "A", unit, live(4), open.get("A"), chemistry);
            self.display(ui, 2.0 * unit + gap, state.as_ref().filter(|_| fresh), &open);
            self.slot(ui, "B", unit, live(5), open.get("B"), chemistry);
        });
        ui.add_space(6.0);
        // in the order of the slots, not of the clicks
        let mut shown: Vec<Session> = self.data.sessions.iter().filter(|s| self.chosen.contains(&s.id)).cloned().collect();
        shown.sort_by_key(|s| SLOTS.iter().position(|n| *n == s.slot));
        for s in &shown {
            self.curves(ui, s);
        }
        if shown.is_empty() {
            let text = if open.is_empty() {
                "Put batteries into the charger and start a program there. They show up here by themselves."
            } else {
                "Click a battery to see its curves, Ctrl + click more of them to compare."
            };
            ui.label(RichText::new(text).color(dim(ui)));
        }
    }

    fn slot(&mut self, ui: &mut Ui, name: &str, width: f32, live: Option<&Slot>, cur: Option<&Session>, chemistry: &str) {
        let b = cur.and_then(|c| self.data.battery(c.battery.as_deref())).cloned();
        let warn = b.as_ref().and_then(|b| warning(name, b, chemistry));
        let danger = warn.as_ref().is_some_and(|w| w.dangerous) || cur.is_some_and(|c| c.mode == "Error");
        let chosen = cur.is_some_and(|c| self.chosen.contains(&c.id));
        let frame = card(ui).inner_margin(10);
        let mut pick = false;
        // the card takes its clicks before its buttons are made, so that they lie on top
        let r = ui.scope_builder(egui::UiBuilder::new().id_salt(("slot", name)).sense(Sense::click()), |ui| {
            frame.show(ui, |ui| {
                ui.set_width(width - 22.0);
                ui.set_min_height(CARD);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = vec2(10.0, 3.0);
                    let block = name >= "A";
                    let size = b.as_ref().map_or(if block { "9V" } else { "AA" }, |b| &b.model.size);
                    // a D is clearly the largest, the others are about as high as each other. The thin ones are wider than in real life
                    let size = match size {
                        "AAA" => vec2(34.0, 116.0),
                        "C" => vec2(67.0, 128.0),
                        "D" => vec2(82.0, 150.0),
                        "9V" => vec2(66.0, 122.0),
                        _ => vec2(44.0, 129.0),
                    };
                    let (area, _) = ui.allocate_exact_size(vec2(size.x.max(52.0), CARD), Sense::hover());
                    let area = egui::Rect::from_center_size(area.center(), size);
                    let look = cur.map(|c| look(c, b.as_ref(), self.known(b.as_ref()), live.and_then(|l| l.symbol)));
                    match &look {
                        Some((level, color, moving, _)) => {
                            draw::battery(ui, area, *level, *color, block, if live.is_some() { *moving } else { 0.0 })
                        }
                        None => draw::battery(ui, area, 0.0, GREEN, block, 0.0),
                    }
                    if look.as_ref().is_some_and(|l| l.0 == 1.0) {
                        tick(ui, area);
                    }
                    ui.vertical(|ui| {
                        ui.label(RichText::new(format!("Slot {name}")).small().color(dim(ui)));
                        let (Some(cur), Some((_, color, _, word))) = (cur, look) else {
                            ui.label(RichText::new("empty").color(dim(ui)));
                            return;
                        };
                        match &b {
                            Some(b) => {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().interact_size.y = 24.0;
                                    ui.label(RichText::new(b.no.to_string()).size(22.0).strong());
                                    if !b.place.is_empty() {
                                        small_tag(ui, &b.place);
                                    }
                                });
                                let mut line =
                                    |text: String| ui.add(egui::Label::new(RichText::new(text).small().color(dim(ui))).truncate());
                                line(label(b));
                                line(format!("label {} mAh", b.model.rated));
                                let now = crate::work::now();
                                // in the place of the old measurement: that is why, and nothing moves
                                if self.data.due.missed(cur, b, now) {
                                    let age = self.data.due.age(b, now).unwrap_or_default();
                                    ui.add(egui::Label::new(RichText::new("CYCLE is due").small().strong().color(ORANGE)).truncate())
                                        .on_hover_text(format!(
                                            "It was measured {age} ago. CYCLE instead of a charge tells what it holds now."
                                        ));
                                } else if let Some(t) = before(cur, &self.data.past, self.data.dates) {
                                    line(t);
                                }
                            }
                            None => {
                                // on its own line: the store must be free again when the button wants to change something
                                let guess = self.shared.live().guess.get(name).cloned();
                                if let Some(g) = self.data.battery(guess.as_deref()).cloned() {
                                    if ui.add(strong_button(&format!("Still {}?", g.no))).clicked() {
                                        let id = cur.id.clone();
                                        self.act(|s| s.assign(&id, Some(&g.id)));
                                    }
                                    pick |= ui.button("Another one").clicked();
                                } else {
                                    pick |= ui.add(strong_button("Which battery?")).clicked();
                                }
                            }
                        }
                        if let Some(w) = &warn {
                            ui.label(RichText::new(&w.text).small().strong().color(if w.dangerous { RED } else { ORANGE }));
                        }
                        if cur.mode == "Error" {
                            ui.label(
                                RichText::new("The charger refuses it. Take it out and look what is printed on it.")
                                    .small()
                                    .strong()
                                    .color(RED),
                            );
                            return;
                        }
                        let out = cur.mode == "Discharging";
                        ui.label(RichText::new(format!("{:.0} mAh", if out { cur.discharged } else { cur.charged })).size(18.0));
                        ui.label(RichText::new(word).color(color));
                        if live.is_some_and(Slot::trickle) {
                            ui.label(RichText::new("being topped up").small().color(dim(ui)));
                        }
                        if let Some(s) = live {
                            let color = if b.as_ref().is_some_and(|b| hurried(b, s)) { ORANGE } else { dim(ui) };
                            ui.label(RichText::new(format!("{:.2} V, {}", s.volts, draw::amps(s.amps, block))).small().color(color));
                        }
                        let program = cur
                            .program
                            .as_deref()
                            .filter(|p| *p != "Charge")
                            .map(|p| format!("{}, ", p.to_uppercase()))
                            .unwrap_or_default();
                        ui.label(RichText::new(format!("{program}{}", duration(cur.minutes))).small().color(dim(ui)));
                    });
                });
            })
        });
        if danger || chosen {
            // painted over the card: a thicker frame would take more room, and everything beside it would move
            ui.painter().rect_stroke(
                r.response.rect,
                12,
                egui::Stroke::new(2.0, if danger { RED } else { BLUE }),
                egui::StrokeKind::Inside,
            );
        }
        if pick && let Some(c) = cur {
            self.form = Form::Pick { session: c.id.clone(), slot: name.into(), find: String::new() };
            return;
        }
        if let Some(c) = cur {
            let hit = r.response;
            if hit.clicked() {
                if ui.input(|i| i.modifiers.command) {
                    if chosen {
                        self.chosen.retain(|id| *id != c.id);
                    } else {
                        self.chosen.push(c.id.clone());
                    }
                } else {
                    self.choose(&c.id);
                }
            }
            hit.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    }

    /// Only this charge; none if it was the only one already.
    fn choose(&mut self, id: &str) {
        self.chosen = if self.chosen == [id] { Vec::new() } else { vec![id.into()] };
    }

    /// Between A and B, where the charger has its display: when what is ready.
    fn display(&self, ui: &mut Ui, width: f32, live: Option<&State>, open: &BTreeMap<String, Session>) {
        card(ui).fill(ui.visuals().extreme_bg_color).inner_margin(egui::Margin::symmetric(18, 11)).show(ui, |ui| {
            ui.set_width(width - 38.0);
            ui.set_min_height(CARD - 2.0);
            ui.vertical(|ui| {
                // low lines: there can be six of them
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.spacing_mut().interact_size.y = 18.0;
                let lines: Vec<(&str, &Session, String, Color32)> = SLOTS
                    .iter()
                    .filter_map(|&n| {
                        let s = open.get(n)?;
                        let slot = live.and_then(|l| l.slots.iter().find(|x| x.name == n));
                        let b = self.data.battery(s.battery.as_deref());
                        let (text, color) = outlook(s, b, self.known(b), slot.map_or(0.0, |x| x.amps), slot.and_then(|x| x.symbol));
                        Some((n, s, text, color))
                    })
                    .collect();
                if lines.is_empty() {
                    ui.add_space(CARD * 0.3);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("Nothing in the charger").size(18.0).color(dim(ui)));
                        ui.label(RichText::new("Put batteries in and start a program there.").small().color(dim(ui)));
                    });
                    return;
                }
                let fast: Vec<&Battery> = live
                    .iter()
                    .flat_map(|l| &l.slots)
                    .filter_map(|x| {
                        let b = self.data.battery(open.get(x.name)?.battery.as_deref())?;
                        hurried(b, x).then_some(b)
                    })
                    .collect();
                let done = lines.iter().all(|l| matches!(&*l.1.mode, "Ready" | "Error"));
                ui.label(RichText::new(if done { "All ready" } else { "Progress" }).size(18.0).strong().color(if done {
                    GREEN
                } else {
                    ui.visuals().text_color()
                }));
                for (n, s, text, color) in lines {
                    ui.horizontal(|ui| {
                        let no = self.data.battery(s.battery.as_deref()).map_or(format!("slot {n}"), |b| b.no.to_string());
                        ui.add_sized([54.0, 18.0], egui::Label::new(RichText::new(no).strong()).halign(Align::Min));
                        ui.add(egui::Label::new(RichText::new(text).color(color)).truncate());
                    });
                }
                for x in live.iter().flat_map(|l| &l.slots) {
                    let Some(s) = open.get(x.name) else { continue };
                    let b = self.data.battery(s.battery.as_deref());
                    if let (Some(b), Some((why, _))) = (b, hint(s, b, self.known(b), x.amps)) {
                        let text = format!("{} {why}. If it is hot, take it out!", b.no);
                        ui.add(egui::Label::new(RichText::new(&text).small().strong().color(ORANGE)).truncate()).on_hover_text(text);
                    }
                }
                if !fast.is_empty() {
                    let who: Vec<String> = fast.iter().map(|b| b.no.to_string()).collect();
                    let gentle = fast.iter().filter_map(|b| settings(&b.model.size, &b.model.tech, b.model.rated).0).min().unwrap_or(500);
                    let text = format!("{}: fast charging, may shorten the life. Gentler: ADJ-CHA {gentle} mA.", who.join(", "));
                    ui.label(RichText::new(text).small().color(ORANGE));
                }
            });
        });
    }

    /// Measured before.
    fn known(&self, b: Option<&Battery>) -> Option<f64> {
        self.data.capacities.get(&b?.id).copied()
    }

    fn curves(&mut self, ui: &mut Ui, s: &Session) {
        // while it is running, fresh every ten seconds
        let seen = self.shared.store().open_sessions().get(&s.slot).filter(|o| o.id == s.id).map_or(s.seen, |o| o.seen);
        self.curves.retain(|c| self.chosen.contains(&c.session));
        if !self.curves.iter().any(|c| c.session == s.id && seen - c.seen <= 10.0) {
            let samples = self.shared.store().samples(&s.id).unwrap_or_default();
            self.curves.retain(|c| c.session != s.id);
            self.curves.push(draw::Curves::new(&Session { seen, ..s.clone() }, &samples));
        }
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let who = self.data.battery(s.battery.as_deref()).cloned();
                match &who {
                    Some(b) => {
                        ui.label(RichText::new(format!("Battery {}", b.no)).size(18.0).strong());
                    }
                    None => {
                        ui.label(RichText::new("Unknown battery").size(18.0).strong());
                    }
                }
                ui.label(
                    RichText::new(format!(
                        "Slot {}, {} since {}",
                        s.slot,
                        s.program.as_deref().unwrap_or("in"),
                        self.data.dates.when(s.started)
                    ))
                    .color(dim(ui)),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        self.chosen.retain(|id| *id != s.id);
                    }
                    if let (Some(b), None) = (&who, &self.battery)
                        && ui.button("All about it").clicked()
                    {
                        self.battery = Some(b.id.clone());
                        self.chosen.clear();
                    }
                    // what still runs is no entry of the history yet
                    let removed = self.data.removed.iter().any(|x| x.id == s.id);
                    if removed && ui.button("Put back").clicked() && self.act(|x| x.remove_session(&s.id, false)).is_some() {
                        self.chosen.retain(|id| *id != s.id);
                    }
                    let in_charger = self.shared.store().open_sessions().values().any(|x| x.id == s.id);
                    if !removed
                        && !in_charger
                        && ui.button("Remove").on_hover_text("Takes this charge out of the history, a test for example.").clicked()
                    {
                        self.form = Form::Remove(Box::new(s.clone()));
                    }
                    if ui.button(if who.is_some() { "Wrong battery?" } else { "Which battery?" }).clicked() {
                        self.form = Form::Pick { session: s.id.clone(), slot: s.slot.clone(), find: String::new() };
                    }
                });
            });
            if let Some(c) = self.curves.iter().find(|c| c.session == s.id) {
                c.show(ui, self.data.dates);
            }
        });
        ui.add_space(8.0);
    }

    // ---- batteries ----

    pub fn batteries(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui.add(strong_button("+ Add batteries")).clicked() {
                self.form = Form::add(&self.data, None);
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.find)
                    .hint_text("Find: number, vendor, torch ...")
                    .desired_width(260.0)
                    .margin(vec2(10.0, 6.0)),
            );
            if ui.button("Find a set").on_hover_text("Batteries that fit together, for a device that needs several").clicked() {
                self.form = Form::set(&self.data, self.filter.sizes.iter().next());
            }
            if ui.button("Types").clicked() {
                self.form = Form::Types;
            }
            if ui.button("Stickers").clicked() {
                self.form = Form::stickers(&self.data, None);
            }
        });
        let places = self.in_chargers();
        self.filters(ui, &places);
        let mut seen: Vec<Battery> =
            self.data.batteries.iter().filter(|b| hit(b, &self.find) && self.filter.fits(b, &places, &self.data)).cloned().collect();
        if seen.is_empty() {
            let text = if self.data.batteries.is_empty() {
                "No batteries yet. Add some, or put one into the charger and tell which one it is."
            } else {
                "Nothing found."
            };
            ui.label(RichText::new(text).color(dim(ui)));
            return;
        }
        self.together(ui, &seen);
        let mut charges = std::collections::HashMap::<&str, (usize, f64)>::new();
        for s in &self.data.sessions {
            if let Some(b) = self.data.battery(s.battery.as_deref()) {
                let e = charges.entry(&b.id).or_insert((0, 0.0));
                *e = (e.0 + usize::from(s.counts(b.model.rated)), e.1.max(s.seen));
            }
        }
        let order = self.order.get("batteries").copied();
        let (now, again) = (crate::work::now(), self.data.due.on());
        sort(&mut seen, order, |b, column| {
            let (n, last) = charges.get(&*b.id).copied().unwrap_or_default();
            // without the next CYCLE that column isn't there
            match if again || column < 5 { column } else { column + 1 } {
                0 => By::number(b.no as f64),
                1 => By::text(&label(b)),
                2 => By::number(SIZES.iter().position(|s| *s == b.model.size).unwrap_or(SIZES.len()) as f64),
                3 => places.get(&b.id).map(|p| By::Number(p.order)),
                4 if b.model.tech == "Li-ion" => None,
                4 => By::number(self.data.capacities.get(&b.id)? / b.model.rated as f64),
                5 => By::number(self.data.due.left(b, now)? as f64),
                6 => By::number(n as f64),
                7 => By::more_than_0(last),
                8 => By::text(used_in(b)),
                _ => By::text(&b.note),
            }
        });
        let (mut go, mut charger) = (None, None);
        // the row whose box was clicked, or that was clicked with Ctrl or Shift
        let mut tick = None;
        let mut title = None;
        let mut own = self.widths.get("batteries").cloned().unwrap_or_default();
        let foot = RichText::new("Health is measured by the charger's programs CYCLE and ALIVE. A + means: used before it was added, so there were more charges. Only those with at least a tenth of the capacity count.").small().color(dim(ui));
        let foot = egui::WidgetText::from(foot).into_galley(ui, None, ui.available_width(), egui::TextStyle::Small);
        let high = self.rows_high(ui, foot.size().y + ui.spacing().item_spacing.y);
        // one line; cut off, it shows all of it under the mouse
        let note = |b: &Battery| b.note.split_whitespace().collect::<Vec<_>>().join(" ");
        card(ui).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
            let inside = longest(ui, seen.iter().filter_map(|b| Some(places.get(&b.id)?.text.clone()))).max(100.0);
            let mut columns = vec![
                Col::fixed("No.", 76.0),
                Col::text("Battery", 100.0, longest(ui, seen.iter().map(label))),
                Col::fixed("Size", 45.0),
                Col::fixed("In the charger", inside),
                Col::fixed("Health", 190.0),
                Col::fixed("Next CYCLE", 92.0),
                Col::fixed("Charges", 64.0),
                Col::fixed("Last time", self.data.dates.width()),
                Col::text("Used in", 70.0, longest(ui, seen.iter().map(|b| used_in(b).to_string()))),
                Col::fixed("Note", 60.0),
            ];
            if !again {
                columns.remove(5);
            }
            // the texts have colors of their own: a ticked row is only a little blue
            let ink = ui.visuals().text_color();
            let selection = &mut ui.visuals_mut().selection;
            (selection.bg_fill, selection.stroke.color) = (BLUE.gamma_multiply(0.2), ink);
            title = table(ui, "batteries", &columns, &mut own, order, (seen.len(), Some(high)), |row, i| {
                let b = &seen[i];
                let (n, last) = charges.get(&*b.id).copied().unwrap_or_default();
                let faded = |ui: &Ui, t: String| RichText::new(t).color(if b.retired { dim(ui) } else { ui.visuals().text_color() });
                row.set_selected(self.ticked.contains(&b.id));
                row.col(|ui| {
                    let mut on = self.ticked.contains(&b.id);
                    // an empty box must be seen, too
                    ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::new(1.0, dim(ui));
                    let r = ui.checkbox(&mut on, "");
                    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, format!("Choose {}", b.no)));
                    if r.clicked() {
                        tick = Some((i, ui.input(|i| i.modifiers.shift)));
                    }
                    ui.label(faded(ui, b.no.to_string()).strong());
                });
                row.col(|ui| drop(ui.add(egui::Label::new(faded(ui, label(b))).truncate())));
                row.col(|ui| drop(ui.label(faded(ui, b.model.size.clone()))));
                row.col(|ui| {
                    let Some(p) = places.get(&b.id) else { return };
                    let text = egui::Label::new(RichText::new(&p.text).color(p.color.unwrap_or(dim(ui)))).truncate();
                    match &p.session {
                        Some(id) => {
                            let r = ui.add(text.sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
                            if r.on_hover_text("Show it in the charger").clicked() {
                                charger = Some(id.clone());
                            }
                        }
                        None => drop(ui.add(text).on_hover_text(p.why)),
                    }
                });
                row.col(|ui| self.health(ui, b));
                if again {
                    row.col(|ui| {
                        let Some(left) = self.data.due.left(b, now) else { return };
                        let color = if left > 0 { dim(ui) } else { ORANGE };
                        let r = ui.label(RichText::new(due::words(left)).color(color));
                        if left <= 0 {
                            r.on_hover_text(format!("Due: it was measured {} ago.", self.data.due.age(b, now).unwrap_or_default()));
                        }
                    });
                }
                row.col(|ui| drop(ui.label(faded(ui, count(b, n)))));
                row.col(|ui| {
                    drop(ui.label(RichText::new(if last > 0.0 { self.data.dates.when(last) } else { "never".into() }).color(dim(ui))))
                });
                row.col(|ui| drop(ui.add(egui::Label::new(faded(ui, used_in(b).into())).truncate())));
                row.col(|ui| drop(ui.add(egui::Label::new(RichText::new(note(b)).color(dim(ui))).truncate())));
                let r = row.response();
                if r.clicked() {
                    let keys = r.ctx.input(|i| i.modifiers);
                    if keys.command || keys.shift {
                        tick = Some((i, keys.shift));
                    } else {
                        go = Some(b.id.clone());
                    }
                }
            });
        });
        if let Some((i, shift)) = tick {
            self.tick(&seen, i, shift);
        }
        self.sort_by("batteries", order, None, title);
        self.keep_widths(ui, "batteries", own);
        if let Some(id) = charger {
            self.go(Page::Charger);
            self.chosen = vec![id];
        } else if go.is_some() {
            self.battery = go;
            self.chosen.clear();
        }
        ui.label(foot);
    }

    /// So high can the rows of a list be that begins here, so that the page itself doesn't have to scroll. `below`: what comes
    /// after the list. In a small window, or below open curves, it is at least a few rows, and then the page scrolls, too.
    fn rows_high(&self, ui: &Ui, below: f32) -> f32 {
        let (top, high) = self.sheet;
        // the titles, and the edges of the card
        let own = 28.0 + ui.spacing().item_spacing.y + 2.0 * 8.0 + 2.0;
        (high - (ui.cursor().top() - top) - own - below).max(4.0 * 36.0)
    }

    /// Always there, so that the list doesn't move away from the mouse with the first tick.
    fn together(&mut self, ui: &mut Ui, seen: &[Battery]) {
        // deleted in the meantime
        self.ticked.retain(|id| self.data.by_id.contains_key(id));
        ui.horizontal(|ui| {
            ui.set_min_height(32.0);
            let n = self.ticked.len();
            if n == 0 {
                ui.label(
                    RichText::new("Tick several batteries to say what they are used in, all at once. Shift ticks a whole row of them.")
                        .color(dim(ui)),
                );
                return;
            }
            ui.label(RichText::new(format!("{n} chosen")).color(BLUE).strong());
            if ui.add(strong_button("Used in ...")).clicked() {
                self.problem = None;
                self.form = Form::used_in(&self.data, &self.ticked);
            }
            if seen.iter().any(|b| !self.ticked.contains(&b.id)) && ui.button(format!("Choose all {} in the list", seen.len())).clicked() {
                self.ticked.extend(seen.iter().map(|b| b.id.clone()));
            }
            if ui.button("Choose none").clicked() {
                self.ticked.clear();
                self.ticked_last = None;
            }
        });
    }

    /// One more or one less. With Shift all from the last one to this one, as they stand in the list.
    fn tick(&mut self, seen: &[Battery], i: usize, shift: bool) {
        let id = &seen[i].id;
        let last = self.ticked_last.as_ref().filter(|_| shift).and_then(|l| seen.iter().position(|b| b.id == *l));
        match last {
            Some(l) => self.ticked.extend(seen[l.min(i)..=l.max(i)].iter().map(|b| b.id.clone())),
            None if self.ticked.remove(id) => {}
            None => drop(self.ticked.insert(id.clone())),
        }
        self.ticked_last = Some(id.clone());
    }

    /// The batteries that are in a charger, as far as anybody knows.
    fn in_chargers(&self) -> HashMap<String, Inside> {
        let (state, fresh) = self.heard();
        let mut all = HashMap::new();
        let was = |s: &Session| format!("was in slot {}, {}", s.slot, self.data.dates.when(s.seen));
        for s in &self.data.elsewhere {
            if let Some(b) = &s.battery {
                let why = "In the charger of another computer, or of the other system on this one. This is the last that is known.";
                all.insert(b.clone(), Inside { text: was(s), color: None, order: 1e3 - s.seen / 1e9, session: None, why });
            }
        }
        let inside = self.inside();
        for (i, name) in SLOTS.iter().enumerate() {
            let Some((s, id)) = inside.get(*name).and_then(|s| Some((s, s.battery.as_ref()?))) else { continue };
            let one = if fresh {
                let symbol = state.as_ref().and_then(|x| x.slots.get(i)).and_then(|l| l.symbol);
                let b = self.data.battery(Some(id));
                let (_, color, _, word) = look(s, b, self.known(b), symbol);
                Inside { text: format!("slot {name}, {word}"), color: Some(color), order: i as f64, session: Some(s.id.clone()), why: "" }
            } else {
                let why = "The charger isn't heard now: it sleeps, or it isn't connected. This is the last that is known.";
                Inside { text: was(s), color: None, order: 100.0 + i as f64, session: None, why }
            };
            all.insert(id.clone(), one);
        }
        all
    }

    /// Below the search: only what there is to choose from.
    fn filters(&mut self, ui: &mut Ui, places: &HashMap<String, Inside>) {
        let mut f = std::mem::take(&mut self.filter);
        let all = &self.data.batteries;
        let some = |of: fn(&Battery) -> &str| -> Vec<String> {
            all.iter().map(|b| of(b).trim()).filter(|t| !t.is_empty()).collect::<BTreeSet<_>>().into_iter().map(String::from).collect()
        };
        let sizes: Vec<&str> = SIZES.into_iter().filter(|s| all.iter().any(|b| b.model.size == *s)).collect();
        f.sizes.retain(|s| sizes.contains(&&**s));
        let lists =
            [("all vendors", some(|b| &b.model.vendor)), ("all types", some(|b| &b.model.tech)), ("used anywhere", some(|b| &b.place))];
        let (capacities, now) = (&self.data.capacities, crate::work::now());
        let healths: Vec<Health> =
            Health::ALL.into_iter().filter(|h| all.iter().any(|b| !b.retired && Health::of(b, capacities) == Some(*h))).collect();
        // measured or deleted in the meantime
        f.health = f.health.filter(|h| healths.contains(h));
        let kind = f.model.as_ref().and_then(|id| all.iter().find(|b| b.model.id == *id)).map(|b| &b.model);
        if kind.is_none() {
            f.model = None;
        }
        f.others.retain(|v| all.iter().any(|b| b.model.vendor.trim() == v));
        f.active &= all.iter().any(|b| b.retired);
        let measure = all.iter().any(|b| to_measure(b, &self.data, now));
        f.due &= measure;
        ui.horizontal_wrapped(|ui| {
            // only from the page Fleet: here the search does the same
            if let Some(m) = kind
                && ui.add(chip(true, format!("{} {}, {} mAh", m.vendor, m.name, m.rated).trim())).on_hover_text("Only this type").clicked()
            {
                f.model = None;
            }
            if !f.others.is_empty() {
                let names = f.others.iter().map(String::as_str).collect::<Vec<_>>().join(", ");
                if ui.add(chip(true, "Other vendors")).on_hover_text(names).clicked() {
                    f.others.clear();
                }
            }
            if sizes.len() > 1 {
                for s in sizes {
                    let on = f.sizes.contains(s);
                    if ui.add(chip(on, s)).clicked() && !f.sizes.remove(s) {
                        f.sizes.insert(s.into());
                    }
                }
            }
            if (f.inside || !places.is_empty()) && ui.add(chip(f.inside, "In a charger")).clicked() {
                f.inside = !f.inside;
            }
            if all.iter().any(|b| b.retired) && ui.add(chip(f.active, "Without retired")).clicked() {
                f.active = !f.active;
            }
            if measure && ui.add(chip(f.due, "To measure")).on_hover_text("Never measured, or so long ago that it is due again").clicked() {
                f.due = !f.due;
            }
            if healths.len() > 1 || f.health.is_some() {
                let text = match f.health {
                    Some(h) => RichText::new(h.name()).color(BLUE).strong(),
                    None => RichText::new("any health"),
                };
                egui::ComboBox::from_id_salt("health").selected_text(text).show_ui(ui, |ui| {
                    ui.selectable_value(&mut f.health, None, "any health");
                    for h in healths {
                        ui.selectable_value(&mut f.health, Some(h), h.name());
                    }
                });
            }
            for ((every, values), chosen) in lists.into_iter().zip([&mut f.vendor, &mut f.tech, &mut f.place]) {
                // changed or deleted in the meantime
                if chosen.as_ref().is_some_and(|c| !values.contains(c)) {
                    *chosen = None;
                }
                if values.len() < 2 && chosen.is_none() {
                    continue;
                }
                let text = match &*chosen {
                    Some(c) => RichText::new(tech(c)).color(BLUE).strong(),
                    None => RichText::new(every),
                };
                egui::ComboBox::from_id_salt(every).selected_text(text).show_ui(ui, |ui| {
                    ui.selectable_value(chosen, None, every);
                    for v in values {
                        let name = tech(&v).to_string();
                        ui.selectable_value(chosen, Some(v), name);
                    }
                });
            }
            // one vendor instead of the small ones: both together would often find nothing
            if f.vendor.is_some() {
                f.others.clear();
            }
            if f.on() {
                let n = all.iter().filter(|b| f.fits(b, places, &self.data)).count();
                ui.label(RichText::new(format!("{n} of {}", all.len())).color(BLUE));
                if ui.button("Show all").clicked() {
                    f = Filter::default();
                }
            }
        });
        self.filter = f;
    }

    fn health(&self, ui: &mut Ui, b: &Battery) {
        if b.model.tech == "Li-ion" {
            ui.label(RichText::new("not for this charger").color(RED));
        } else if let Some(c) = self.data.capacities.get(&b.id) {
            let part = c / b.model.rated as f64;
            let (color, _) = health(part);
            bar(ui, part as f32, color, 60.0);
            ui.label(percent(part));
            ui.label(RichText::new(format!("{c:.0} mAh")).color(dim(ui)));
        } else {
            ui.label(RichText::new("not measured yet").color(dim(ui)));
        }
    }

    pub fn one_battery(&mut self, ui: &mut Ui, id: &str) {
        let Some(b) = self.data.battery(Some(id)).cloned() else {
            self.battery = None;
            return;
        };
        let sessions: Vec<Session> = self.data.sessions.iter().filter(|s| s.battery.as_deref() == Some(id)).cloned().collect();
        ui.horizontal(|ui| {
            if ui.button("< Back").clicked() {
                self.battery = None;
                self.chosen.clear();
            }
            ui.label(RichText::new(format!("Battery {}", b.no)).heading().strong());
            ui.label(
                RichText::new(format!("{}, {}, {} mAh, {}", label(&b), b.model.size, b.model.rated, tech(&b.model.tech))).color(dim(ui)),
            );
            if !b.place.is_empty() {
                tag(ui, &b.place, BLUE);
            }
            if b.retired {
                tag(ui, "retired", ORANGE);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Edit").clicked() {
                    self.form = Form::edit(&b);
                }
                if ui.button("Sticker").clicked() {
                    self.form = Form::stickers(&self.data, Some(b.no));
                }
            });
        });
        let measured: Vec<(f64, f64)> = sessions.iter().rev().filter_map(|s| Some((s.started, s.capacity?))).collect();
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let into: f64 = sessions.iter().map(|s| s.charged).sum();
            let with = sessions.iter().find(|s| s.capacity.is_some()).and_then(|s| self.shared.store().measured_with(&s.id).ok()?);
            let facts = |ui: &mut Ui| {
                match measured.last() {
                    Some(&(t, c)) => {
                        let part = c / b.model.rated as f64;
                        let (color, word) = health(part);
                        ui.label(RichText::new(percent(part)).size(44.0).strong().color(color));
                        ui.label(format!("{word}: holds {c:.0} of {} mAh", b.model.rated));
                        let with = with.map(|a| format!(", discharged with {}", draw::amps(a, b.model.size == "9V"))).unwrap_or_default();
                        ui.label(RichText::new(format!("measured {}{with}", self.data.dates.when(t))).color(dim(ui)));
                    }
                    None => {
                        ui.label(RichText::new("Not measured yet").size(22.0));
                        ui.label(RichText::new("Start CYCLE on the charger to find out how much it really holds.").color(dim(ui)));
                    }
                }
                ui.add_space(8.0);
                egui::Grid::new("facts").num_columns(2).spacing(vec2(18.0, 5.0)).show(ui, |ui| {
                    let mut row = |name: &str, text: &str| {
                        if !text.is_empty() {
                            ui.label(RichText::new(name).color(dim(ui)));
                            ui.label(text);
                            ui.end_row();
                        }
                    };
                    row(
                        "Charges",
                        &format!(
                            "{}, {:.1} Ah altogether",
                            count(&b, sessions.iter().filter(|s| s.counts(b.model.rated)).count()),
                            into / 1000.0
                        ),
                    );
                    row("When added", if b.fresh { "brand new" } else { "used before" });
                    let ma = |x: Option<i64>| x.map_or("automatic".into(), |x| format!("{x} mA"));
                    let (charge, discharge) = settings(&b.model.size, &b.model.tech, b.model.rated);
                    if b.model.size != "9V" && b.model.tech != "Li-ion" {
                        row("For CYCLE", &format!("ADJ-CHA {}, ADJ-DIS {}", ma(charge), ma(discharge)));
                    }
                    row(
                        "Next CYCLE",
                        &self
                            .data
                            .due
                            .left(&b, crate::work::now())
                            .map_or(String::new(), |d| if d > 0 { due::words(d) } else { format!("due, {}", due::words(d)) }),
                    );
                    row("Bought", &b.bought);
                    row("Note", &b.note);
                });
            };
            if measured.len() > 1 {
                ui.columns(2, |c| {
                    facts(&mut c[0]);
                    c[1].label(RichText::new("Capacity over its life, mAh").strong());
                    draw::life(&mut c[1], id, &measured, b.model.rated as f64, self.data.dates);
                });
            } else {
                facts(ui);
            }
        });
        ui.add_space(4.0);
        self.charges(ui, &sessions, false);
    }

    // ---- history ----

    pub fn history(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.find)
                    .hint_text("Find: number, vendor, torch ...")
                    .desired_width(260.0)
                    .margin(vec2(10.0, 6.0)),
            );
            let n = self.data.removed.len();
            if n == 0 {
                self.show_removed = false;
            } else if ui.selectable_label(self.show_removed, format!("Removed ({n})")).clicked() {
                self.show_removed = !self.show_removed;
                self.chosen.clear();
            }
        });
        let find = self.find.trim();
        let from = if self.show_removed { &self.data.removed } else { &self.data.sessions };
        let seen: Vec<Session> = from
            .iter()
            .filter(|s| find.is_empty() || self.data.battery(s.battery.as_deref()).is_some_and(|b| hit(b, find)))
            .cloned()
            .collect();
        self.charges(ui, &seen, true);
    }

    fn charges(&mut self, ui: &mut Ui, all: &[Session], who: bool) {
        if let Some(s) = all.iter().find(|s| self.chosen.contains(&s.id)).cloned() {
            self.curves(ui, &s);
        }
        if all.is_empty() {
            ui.label(RichText::new("Nothing here yet.").color(dim(ui)));
            return;
        }
        let id = if who { "charges" } else { "charges of one" };
        // the newest first, until somebody wants something else
        let usual = Some((0, true));
        let order = self.order.get(id).copied().or(usual);
        let mut all: Vec<&Session> = all.iter().collect();
        sort(&mut all, order, |s, column| match column {
            0 => By::number(s.started),
            1 if who => By::number(self.data.battery(s.battery.as_deref())?.no as f64),
            1 => By::text(&s.slot),
            2 => By::text(s.program.as_deref()?),
            3 => By::more_than_0(s.charged),
            4 => By::more_than_0(s.discharged),
            5 => By::more_than_0(s.capacity?),
            6 => By::number(s.minutes as f64),
            _ => By::text(end(s).0),
        });
        // the page of one battery has more above it, and scrolls as a whole
        let high = who.then(|| self.rows_high(ui, 0.0));
        let mut go = None;
        let mut title = None;
        let mut own = self.widths.get(id).cloned().unwrap_or_default();
        card(ui).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
            let first = if who {
                // the number, a gap, and the name
                let name = |s: &&Session| self.data.battery(s.battery.as_deref()).map(|b| format!("{}   {}", b.no, label(b)));
                Col::text("Battery", 150.0, longest(ui, all.iter().filter_map(name)) + 10.0)
            } else {
                Col::fixed("Slot", 60.0)
            };
            title = table(
                ui,
                id,
                &[
                    Col::fixed("When", self.data.dates.width() + 20.0),
                    first,
                    Col::fixed("Program", 90.0),
                    Col::fixed("In", 95.0),
                    Col::fixed("Out", 95.0),
                    Col::fixed("Capacity", 110.0),
                    Col::fixed("Time", 80.0),
                    Col::fixed("End", 120.0),
                ],
                &mut own,
                order,
                (all.len(), high),
                |row, i| {
                    let s = all[i];
                    row.set_selected(self.chosen.contains(&s.id));
                    row.col(|ui| drop(ui.label(self.data.dates.when(s.started))));
                    row.col(|ui| {
                        let b = self.data.battery(s.battery.as_deref());
                        match (who, b) {
                            (true, Some(b)) => {
                                ui.label(RichText::new(b.no.to_string()).strong());
                                ui.add(egui::Label::new(RichText::new(label(b)).color(dim(ui))).truncate());
                            }
                            (true, None) => drop(ui.label(RichText::new("unknown").color(dim(ui)))),
                            _ => drop(ui.label(&s.slot)),
                        }
                    });
                    row.col(|ui| drop(ui.label(s.program.as_deref().unwrap_or("-"))));
                    let mah = |x: f64| if x > 0.0 { format!("{x:.0} mAh") } else { "-".into() };
                    row.col(|ui| drop(ui.label(mah(s.charged))));
                    row.col(|ui| drop(ui.label(mah(s.discharged))));
                    row.col(|ui| drop(ui.label(RichText::new(s.capacity.map_or("-".into(), mah)).strong())));
                    row.col(|ui| drop(ui.label(duration(s.minutes))));
                    let (word, color) = end(s);
                    row.col(|ui| drop(ui.label(RichText::new(word).color(color.unwrap_or(dim(ui))))));
                    if row.response().clicked() {
                        go = Some(s.id.clone());
                    }
                },
            );
        });
        self.sort_by(id, order, usual, title);
        self.keep_widths(ui, id, own);
        if let Some(go) = go {
            self.choose(&go);
        }
    }

    /// A click on a column's title: by this column, then the other way round, then as `usual` again.
    fn sort_by(&mut self, table: &'static str, order: Option<(usize, bool)>, usual: Option<(usize, bool)>, title: Option<usize>) {
        if let Some(i) = title {
            match next(order, usual, i) {
                Some(o) => drop(self.order.insert(table, o)),
                None => drop(self.order.remove(table)),
            }
        }
    }

    fn keep_widths(&mut self, ui: &Ui, table: &'static str, own: HashMap<String, f32>) {
        if self.widths.get(table).map_or(!own.is_empty(), |old| *old != own) {
            self.widths.insert(table.into(), own);
            self.widths_changed = true;
        }
        // not at every step of the mouse
        if self.widths_changed && !ui.input(|i| i.pointer.any_down()) {
            self.widths_changed = false;
            let text = serde_json::json!(self.widths).to_string();
            let done = self.shared.store().set("columns", &text);
            self.problem = done.err().map(|e| e.to_string()).or(self.problem.take());
        }
    }

    // ---- settings ----

    pub fn settings(&mut self, ui: &mut Ui) {
        ui.set_max_width(760.0);
        let since = {
            let l = self.shared.live();
            l.recorder.filter(|_| l.recording())
        };
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Recording").size(18.0).strong());
            ui.label(
                RichText::new("A small program in the background listens to the charger, also while this window is closed.").color(dim(ui)),
            );
            match since {
                Some((t, _)) => ui.label(RichText::new(format!("running since {}", self.data.dates.when(t))).color(GREEN)),
                None => ui.label(RichText::new("not running").color(RED)),
            };
            let mut on = self.at_login;
            if ui.checkbox(&mut on, "Start it at login").changed() {
                self.log_in(on);
            }
        });
        let phone = self.shared.live().phone.clone();
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Phone").size(18.0).strong());
            ui.label(
                RichText::new("The app reads the stickers on your batteries with the camera and tells which one is in which slot.")
                    .color(dim(ui)),
            );
            if let Some(key) = &phone.offer {
                ui.horizontal(|ui| {
                    draw::qr(ui, &key.invitation(), 230.0);
                    ui.vertical(|ui| {
                        ui.add_space(20.0);
                        ui.label("1. Open the app on the phone. It must be in the same network.");
                        ui.label("2. Tap \"Pair with a computer\".");
                        ui.label("3. Point the camera at this code.");
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Don't show it to anybody else: whoever has the code can take the phone's place.")
                                .small()
                                .color(dim(ui)),
                        );
                        if ui.button("Cancel").clicked() {
                            let done = self.shared.set_offer(None);
                            self.problem = done.err().map(|e| e.to_string());
                        }
                    });
                });
                return;
            }
            if !phone.paired {
                ui.label(RichText::new("No phone is paired.").color(ORANGE));
            }
            if phone.paired {
                let text = match &phone.seen {
                    Some((name, _)) if phone.connected => format!("Connected with {name}."),
                    Some((name, t)) => {
                        format!("Paired with {name}, last here {}. Open the app there to connect.", self.data.dates.when(*t))
                    }
                    None => "Paired, but not here since the recorder has started. Open the app on the phone.".into(),
                };
                ui.label(RichText::new(text).color(GREEN));
            }
            if ui.add(if phone.paired { egui::Button::new("Pair another phone") } else { strong_button("Pair a phone") }).clicked() {
                let done = battery_core::pair::Key::random().map_err(Into::into).and_then(|k| self.shared.set_offer(Some(k)));
                self.problem = done.err().map(|e| e.to_string());
            }
        });
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Several computers").size(18.0).strong());
            ui.label(RichText::new("Choose the same folder on every computer: on a NAS, or one that Nextcloud, Syncthing, Dropbox or OneDrive keeps in sync. Then they share one history. It is a backup, too.").color(dim(ui)));
            let folder = self.data.folder.clone();
            if !folder.is_empty() {
                ui.label(&folder);
                let state = self.shared.live().folder.clone();
                match state {
                    Some(Ok(t)) => drop(ui.label(RichText::new(format!("up to date, {}", self.data.dates.when(t))).color(GREEN))),
                    Some(Err(e)) => drop(ui.label(RichText::new(format!("waiting: {e}")).color(ORANGE))),
                    None => drop(ui.label(RichText::new("reading ...").color(dim(ui)))),
                }
            }
            ui.horizontal(|ui| {
                if ui.button(if folder.is_empty() { "Choose a folder" } else { "Another folder" }).clicked()
                    && let Some(f) = rfd::FileDialog::new().set_title("The common folder").pick_folder()
                {
                    self.act(|s| {
                        battery_core::diary::join(&f)?;
                        s.set("folder", f.to_str().ok_or("this folder's name can't be used")?)
                    });
                }
                if !folder.is_empty() && ui.button("Stop sharing").clicked() {
                    self.act(|s| s.set("folder", ""));
                }
            });
        });
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Measure again").size(18.0).strong());
            ui.label(
                RichText::new("Batteries get weaker. After this time this program tells when a new CYCLE is due. Only for this computer.")
                    .color(dim(ui)),
            );
            let old = due::choice(self.shared.store().setting("again").ok().flatten().as_deref());
            let mut new = old;
            egui::ComboBox::from_id_salt("again").width(230.0).selected_text(due::CHOICES[old].1).show_ui(ui, |ui| {
                for (i, c) in due::CHOICES.iter().enumerate() {
                    ui.selectable_value(&mut new, i, c.1);
                }
            });
            if new != old {
                self.act(|s| s.set("again", due::CHOICES[new].0));
                // the list can have a column more or less now
                self.order.remove("batteries");
            }
        });
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Date and time").size(18.0).strong());
            ui.label(RichText::new("How they are written in the lists. Only for this computer.").color(dim(ui)));
            let now = crate::work::now();
            let example = |d: draw::Dates| if d == draw::Dates::Words { format!("in words: {}", d.when(now)) } else { d.when(now) };
            let mut dates = self.data.dates;
            egui::ComboBox::from_id_salt("dates").width(230.0).selected_text(example(dates)).show_ui(ui, |ui| {
                for d in draw::Dates::ALL {
                    ui.selectable_value(&mut dates, d, example(d));
                }
            });
            if dates != self.data.dates {
                self.act(|s| s.set("dates", dates.name()));
            }
        });
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Home Assistant").size(18.0).strong());
            self.home_assistant(ui);
        });
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Newer versions").size(18.0).strong());
            ui.label(
                RichText::new(
                    "Asks GitHub about once a day for the number of the newest release. Nothing about you or your batteries is sent, and nothing is installed by itself.",
                )
                .color(dim(ui)),
            );
            let mut on = newer::wanted(&self.shared.store());
            if ui.checkbox(&mut on, "Tell me when there is a newer version").changed() {
                self.act(|s| s.set(newer::LOOK, if on { "" } else { "off" }));
            }
        });
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Earlier version").size(18.0).strong());
            ui.label(
                RichText::new(
                    "Takes over the history of the Python version (batteries.db). Its file is only read, and doing it twice does no harm.",
                )
                .color(dim(ui)),
            );
            if ui.button("Take over a history").clicked()
                && let Some(f) = rfd::FileDialog::new().set_title("batteries.db").add_filter("Database", &["db"]).pick_file()
            {
                self.act(|s| s.import_python(&f));
            }
        });
        ui.label(
            RichText::new(format!(
                "Battery manager {}. For the Voltcraft Charge Manager 2016; not connected with Voltcraft or Conrad.",
                env!("CARGO_PKG_VERSION")
            ))
            .small()
            .color(dim(ui)),
        );
    }
}

pub fn count(b: &Battery, n: usize) -> String {
    if b.fresh { n.to_string() } else { format!("{n}+") }
}

fn tick(ui: &Ui, area: egui::Rect) {
    let c = area.center() + vec2(0.0, area.height() * 0.03);
    // smaller in a thin battery, so that it stays inside
    let k = ((area.width() - 14.0) / 31.0).min(1.0);
    let line = [vec2(-13.0, 1.0), vec2(-4.0, 10.0), vec2(14.0, -10.0)].map(|p| c + p * k);
    ui.painter().add(egui::Shape::line(line.to_vec(), egui::Stroke::new((4.0 * k).max(2.0), Color32::WHITE)));
}

fn note(ui: &mut Ui, color: Color32, text: &str, buttons: impl FnOnce(&mut Ui)) {
    card(ui).stroke(egui::Stroke::new(1.5, color)).inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(text);
            buttons(ui);
        });
    });
}

/// The broker while it is entered.
pub struct BrokerForm {
    to: Config,
    port: String,
    /// The address the pin belongs to.
    before: String,
    trying: Option<Receiver<Result<(), Problem>>>,
    /// The fingerprint of a certificate that nobody vouches for.
    unknown: Option<String>,
    wrong: Option<String>,
}

impl BrokerForm {
    fn new(old: Option<Config>) -> BrokerForm {
        let to = old.unwrap_or(Config { port: 8883, tls: true, ..Config::default() });
        BrokerForm { port: to.port.to_string(), before: to.host.clone(), to, trying: None, unknown: None, wrong: None }
    }

    #[cfg(test)]
    pub fn enter(&mut self, host: &str, port: u16) {
        (self.to.host, self.port) = (host.into(), port.to_string());
    }

    /// In the background: it can take a while until nobody answers.
    fn connect(&mut self, ctx: &egui::Context) {
        (self.unknown, self.wrong) = (None, None);
        let host = self.to.host.trim().to_string();
        if host != self.before {
            // what was trusted there says nothing about this one
            self.to.pin.clear();
        }
        (self.to.host, self.before) = (host.clone(), host);
        match self.port.trim().parse() {
            Ok(p) if p > 0 && !self.to.host.is_empty() => self.to.port = p,
            _ => {
                self.wrong = Some("an address and a port are needed".into());
                return;
            }
        }
        let (tell, hear) = std::sync::mpsc::channel();
        let (to, ctx) = (self.to.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tell.send(Broker::connect(&to, "battery-manager-try", ("battery-manager/try", "")).map(Broker::leave));
            ctx.request_repaint();
        });
        self.trying = Some(hear);
    }
}

/// Never measured, or due again.
fn to_measure(b: &Battery, data: &Data, now: f64) -> bool {
    !b.retired && (Health::of(b, &data.capacities) == Some(Health::Unknown) || data.due.now(b, now))
}

fn used_in(b: &Battery) -> &str {
    if b.retired { "retired" } else { &b.place }
}

/// What a column is sorted by.
#[derive(PartialEq, PartialOrd)]
enum By {
    Number(f64),
    Text(String),
}

impl By {
    fn number(x: f64) -> Option<By> {
        Some(By::Number(x))
    }
    fn more_than_0(x: f64) -> Option<By> {
        (x > 0.0).then_some(By::Number(x))
    }
    fn text(x: &str) -> Option<By> {
        (!x.trim().is_empty()).then(|| By::Text(x.trim().to_lowercase()))
    }
}

/// The order after a click on the title of column `i`; None: the usual one.
fn next(order: Option<(usize, bool)>, usual: Option<(usize, bool)>, i: usize) -> Option<(usize, bool)> {
    let new = match order {
        Some((c, false)) if c == i => (i, true),
        Some((c, true)) if c == i && order != usual => return None,
        _ => (i, false),
    };
    (Some(new) != usual).then_some(new)
}

/// By a column, `true`: the largest first. What has no value there is always at the end, equal ones stay as they were.
fn sort<T>(rows: &mut Vec<T>, order: Option<(usize, bool)>, by: impl Fn(&T, usize) -> Option<By>) {
    let Some((column, down)) = order else { return };
    let mut all: Vec<(Option<By>, T)> = rows.drain(..).map(|x| (by(&x, column), x)).collect();
    all.sort_by(|(a, _), (b, _)| match (a, b) {
        (Some(a), Some(b)) => {
            let o = a.partial_cmp(b).unwrap_or(Ordering::Equal);
            if down { o.reverse() } else { o }
        }
        _ => a.is_none().cmp(&b.is_none()),
    });
    rows.extend(all.into_iter().map(|x| x.1));
}

/// The fonts have none.
fn arrow(ui: &mut Ui, down: bool, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(8.0, 5.0), Sense::hover());
    let points = if down { [r.left_top(), r.right_top(), r.center_bottom()] } else { [r.left_bottom(), r.center_top(), r.right_bottom()] };
    ui.painter().add(egui::Shape::convex_polygon(points.to_vec(), color, egui::Stroke::NONE));
}

/// What the list says about a battery in a charger.
struct Inside {
    text: String,
    /// None: not how it is now.
    color: Option<Color32>,
    order: f64,
    /// The charge that can be opened.
    session: Option<String>,
    why: &'static str,
}

/// How good a battery is, by what it holds. The limits are those of the colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Good,
    Weak,
    Worn,
    Unknown,
}

impl Health {
    pub const ALL: [Health; 4] = [Health::Good, Health::Weak, Health::Worn, Health::Unknown];

    /// None: this charger can't measure it.
    pub fn of(b: &Battery, capacities: &HashMap<String, f64>) -> Option<Health> {
        if b.model.tech == "Li-ion" {
            return None;
        }
        Some(match capacities.get(&b.id).map(|c| health(c / b.model.rated as f64).0) {
            None => Health::Unknown,
            Some(GREEN) => Health::Good,
            Some(ORANGE) => Health::Weak,
            Some(_) => Health::Worn,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Health::Good => "good",
            Health::Weak => "weak",
            Health::Worn => "worn out",
            Health::Unknown => "not measured",
        }
    }
}

/// Which batteries the list shows, besides the search. Nothing chosen: all.
#[derive(Default)]
pub struct Filter {
    sizes: BTreeSet<String>,
    vendor: Option<String>,
    /// Any of these vendors: the small ones, that share a part of the cake.
    others: BTreeSet<String>,
    tech: Option<String>,
    place: Option<String>,
    inside: bool,
    /// Without the retired ones. With a health they are never there: nobody has to measure them.
    active: bool,
    health: Option<Health>,
    /// Those that are to be measured, for the first time or again.
    due: bool,
    /// Id of the type.
    model: Option<String>,
}

/// What the page Fleet opens. It doesn't count retired batteries.
impl Filter {
    pub fn active() -> Filter {
        Filter { active: true, ..Default::default() }
    }
    pub fn size(size: &str) -> Filter {
        Filter { sizes: [size.to_string()].into(), ..Filter::active() }
    }
    pub fn vendor(vendor: &str) -> Filter {
        Filter { vendor: Some(vendor.into()), ..Filter::active() }
    }
    pub fn others<'a>(vendors: impl Iterator<Item = &'a str>) -> Filter {
        Filter { others: vendors.map(String::from).collect(), ..Filter::active() }
    }
    pub fn model(id: &str) -> Filter {
        Filter { model: Some(id.into()), ..Filter::active() }
    }
    pub fn due() -> Filter {
        Filter { due: true, ..Filter::active() }
    }
    pub fn health(h: Health) -> Filter {
        Filter { health: Some(h), ..Filter::active() }
    }
}

impl Filter {
    fn on(&self) -> bool {
        self.inside
            || self.active
            || self.due
            || !self.sizes.is_empty()
            || !self.others.is_empty()
            || self.health.is_some()
            || [&self.vendor, &self.tech, &self.place, &self.model].iter().any(|f| f.is_some())
    }
    fn fits(&self, b: &Battery, places: &HashMap<String, Inside>, data: &Data) -> bool {
        let same = |want: &Option<String>, is: &str| want.as_ref().is_none_or(|w| w == is.trim());
        (self.sizes.is_empty() || self.sizes.contains(&b.model.size))
            && same(&self.vendor, &b.model.vendor)
            && (self.others.is_empty() || self.others.contains(b.model.vendor.trim()))
            && same(&self.tech, &b.model.tech)
            && same(&self.place, &b.place)
            && same(&self.model, &b.model.id)
            && (!self.inside || places.contains_key(&b.id))
            && (!self.active || !b.retired)
            && self.health.is_none_or(|h| !b.retired && Health::of(b, &data.capacities) == Some(h))
            && (!self.due || to_measure(b, data, crate::work::now()))
    }
}

/// A filter to click, that can be seen as one also while it is off.
pub fn chip(on: bool, text: &str) -> egui::Button<'_> {
    egui::Button::selectable(on, text).frame_when_inactive(true)
}

/// A column of a list: at least `min` wide, and with `need` nothing is cut off.
struct Col {
    title: &'static str,
    min: f32,
    need: f32,
}

impl Col {
    fn fixed(title: &'static str, width: f32) -> Col {
        Col { title, min: width, need: width }
    }
    fn text(title: &'static str, min: f32, need: f32) -> Col {
        Col { title, min, need: need.max(min) }
    }
}

/// How wide the longest of these texts is, with a little air.
fn longest(ui: &Ui, texts: impl Iterator<Item = String>) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    texts.map(|t| ui.painter().layout_no_wrap(t, font.clone(), Color32::WHITE).size().x.ceil() + 8.0).fold(0.0, f32::max)
}

/// The columns share the room: first those that need little, the rest equally. The last one gets what is left.
fn share(columns: &[Col], own: &HashMap<String, f32>, room: f32) -> Vec<f32> {
    let last = columns.len() - 1;
    let mut all: Vec<f32> = columns.iter().map(|c| own.get(c.title).map_or(c.min, |w| w.clamp(NARROW, WIDE))).collect();
    let mut wait: Vec<usize> = (0..last).filter(|&i| !own.contains_key(columns[i].title) && columns[i].need > all[i]).collect();
    let mut left = room - all.iter().sum::<f32>();
    wait.sort_by(|&a, &b| (columns[a].need - all[a]).total_cmp(&(columns[b].need - all[b])));
    for (n, &i) in wait.iter().enumerate() {
        let more = (columns[i].need - all[i]).min(left.max(0.0) / (wait.len() - n) as f32);
        all[i] += more;
        left -= more;
    }
    all[last] += left.max(0.0);
    all
}

/// The limits for the mouse.
const NARROW: f32 = 30.0;
const WIDE: f32 = 1500.0;

/// Tells which title was clicked. `own`: the widths that were chosen with the mouse. `n` rows, and with `high` they get
/// no more than this and scroll by themselves, the titles stay.
fn table(
    ui: &mut Ui,
    id: &str,
    columns: &[Col],
    own: &mut HashMap<String, f32>,
    order: Option<(usize, bool)>,
    (n, high): (usize, Option<f32>),
    mut row: impl FnMut(&mut egui_extras::TableRow, usize),
) -> Option<usize> {
    let mut clicked = None;
    egui::ScrollArea::horizontal().id_salt((id, "wide")).show(ui, |ui| {
        let margin = ui.visuals().table.cell_margin.sum().x;
        // the margins at the two ends lie outside
        let bar = if high.is_some() { ui.spacing().scroll.allocated_width() } else { 0.0 };
        let widths = share(columns, own, ui.available_width() - bar - margin * (columns.len() - 1) as f32);
        let mut t = TableBuilder::new(ui)
            .id_salt(id)
            .vscroll(high.is_some())
            .max_scroll_height(high.unwrap_or(f32::INFINITY))
            .min_scrolled_height(high.unwrap_or(0.0))
            .sense(Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center));
        for w in &widths {
            t = t.column(Column::exact(*w));
        }
        let mut heads = Vec::new();
        t.header(28.0, |mut h| {
            for (i, c) in columns.iter().enumerate() {
                let (_, r) = h.col(|ui| {
                    heads.push(ui.max_rect());
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let down = order.filter(|o| o.0 == i).map(|o| o.1);
                    let color = if down.is_some() { ui.visuals().text_color() } else { dim(ui) };
                    ui.label(RichText::new(c.title).small().color(color));
                    if let Some(down) = down {
                        arrow(ui, down, color);
                    }
                });
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    clicked = Some(i);
                }
            }
        })
        .body(|body| {
            body.rows(36.0, n, |mut r| {
                let i = r.index();
                row(&mut r, i)
            })
        });
        // the borders lie on top of the titles, so that they get the mouse first
        for (i, head) in heads.iter().enumerate().take(columns.len() - 1) {
            let x = head.left() + widths[i] + margin / 2.0;
            let area = egui::Rect::from_x_y_ranges(x - 5.0..=x + 5.0, head.y_range());
            let r = ui.interact(area, ui.scope_id().with((id, "border", i)), Sense::click_and_drag());
            let held = r.dragged() || r.hovered();
            let line = egui::Stroke::new(if held { 2.0 } else { 1.0 }, if held { BLUE } else { dim(ui).gamma_multiply(0.4) });
            ui.painter().vline(x, head.shrink2(vec2(0.0, 6.0)).y_range(), line);
            if r.double_clicked() {
                own.clear();
            } else if let (true, Some(p)) = (r.dragged(), r.interact_pointer_pos()) {
                // what is left of it stays where it is, or the border would run away from the mouse
                for (c, w) in columns.iter().zip(&widths).take(i) {
                    if c.need > c.min {
                        own.entry(c.title.into()).or_insert(*w);
                    }
                }
                own.insert(columns[i].title.into(), (p.x - head.left() - margin / 2.0).clamp(NARROW, WIDE).round());
            }
            r.on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
                .on_hover_text("Drag it to change the width. A double click brings back the automatic widths.");
        }
    });
    clicked
}

pub fn hit(b: &Battery, find: &str) -> bool {
    let all = format!("{} {} {} {} {} {}", label(b), b.model.size, tech(&b.model.tech), b.bought, b.place, b.note).to_lowercase();
    find.to_lowercase().split_whitespace().all(|w| {
        if w.bytes().all(|c| c.is_ascii_digit()) {
            b.no.to_string().starts_with(w) || b.model.rated.to_string() == w
        } else {
            all.contains(w)
        }
    })
}

/// Rounded down: 59.9 % is not yet the 60 % where the color changes.
pub fn percent(part: f64) -> String {
    format!("{:.0} %", (part * 100.0).floor())
}

/// A short word that should be seen.
fn tag(ui: &mut Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.25))
        .stroke(egui::Stroke::new(1.0, color))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| ui.label(text));
}

/// The same inside a slot, where there is little room.
fn small_tag(ui: &mut Ui, text: &str) {
    egui::Frame::new()
        .fill(BLUE.gamma_multiply(0.25))
        .stroke(egui::Stroke::new(1.0, BLUE))
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(text).small()).truncate()).on_hover_text(text);
        });
}

#[cfg(test)]
mod tests {
    use super::{By, Col, next, share, sort};
    use std::collections::HashMap;

    #[test]
    fn columns_share_the_room() {
        let columns =
            [Col::fixed("No.", 50.0), Col::text("Battery", 100.0, 160.0), Col::text("Used in", 70.0, 90.0), Col::fixed("Note", 100.0)];
        let auto = HashMap::new();
        // too narrow: the smallest widths, and the list can be scrolled
        assert_eq!(share(&columns, &auto, 200.0), [50.0, 100.0, 70.0, 100.0]);
        // nothing is cut off, and the last one gets what is left
        assert_eq!(share(&columns, &auto, 500.0), [50.0, 160.0, 90.0, 200.0]);
        assert_eq!(share(&columns, &auto, 350.0), [50.0, 115.0, 85.0, 100.0]);
        // the whole width is used
        assert_eq!(share(&columns, &auto, 2000.0), [50.0, 160.0, 90.0, 1700.0]);
        // by hand: exactly this, but still to be found
        let own = HashMap::from([("Battery".to_string(), 120.0), ("Used in".to_string(), -5.0)]);
        assert_eq!(share(&columns, &own, 500.0), [50.0, 120.0, 30.0, 300.0]);
    }

    #[test]
    fn a_third_click_goes_back() {
        let clicks = |usual, columns: &[usize]| {
            let mut own = None;
            columns
                .iter()
                .map(|&i| {
                    own = next(own.or(usual), usual, i);
                    own
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(clicks(None, &[2, 2, 2, 2]), [Some((2, false)), Some((2, true)), None, Some((2, false))]);
        assert_eq!(clicks(None, &[2, 2, 4]), [Some((2, false)), Some((2, true)), Some((4, false))]);
        // the history: the newest first
        let newest = Some((0, true));
        assert_eq!(clicks(newest, &[5, 5, 5]), [Some((5, false)), Some((5, true)), None]);
        assert_eq!(clicks(newest, &[0, 0, 0]), [Some((0, false)), None, Some((0, false))]);
    }

    #[test]
    fn sorting() {
        let by = |x: &(i64, f64), column: usize| if column == 0 { By::number(x.0 as f64) } else { By::more_than_0(x.1) };
        let sorted = |order| {
            let mut all = vec![(10, 5.0), (9, 0.0), (2, 7.0), (30, 5.0)];
            sort(&mut all, order, by);
            all.iter().map(|x| x.0).collect::<Vec<_>>()
        };
        assert_eq!(sorted(None), [10, 9, 2, 30]);
        assert_eq!((sorted(Some((0, false))), sorted(Some((0, true)))), (vec![2, 9, 10, 30], vec![30, 10, 9, 2]));
        // no value: at the end both times; equal ones: as before both times
        assert_eq!((sorted(Some((1, false))), sorted(Some((1, true)))), (vec![10, 30, 2, 9], vec![2, 10, 30, 9]));
        assert!(By::text("alpha") < By::text("Beta") && By::text(" ").is_none());
    }
}
