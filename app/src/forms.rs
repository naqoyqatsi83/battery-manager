//! The windows in the window: adding, editing, choosing.
use crate::draw::{BLUE, GREEN, ORANGE, RED, card, dim, duration, strong_button};
use crate::pages::{chip, end, hit, label, tech};
use crate::sets::{self, Want};
use crate::stickers::{HOW, Paper, Sheet};
use crate::{App, Data};
use battery_core::store::{Battery, Model, SIZES, Session, TECHS};
use eframe::egui::{self, Align, ComboBox, DragValue, Grid, Layout, RichText, TextEdit, Ui, vec2};
use std::collections::BTreeSet;

const VENDORS: [&str; 13] = [
    "Ansmann",
    "Camelion",
    "Duracell",
    "Energizer",
    "Eneloop",
    "Fujitsu",
    "GP",
    "IKEA",
    "Panasonic",
    "Sanyo",
    "Sony",
    "Varta",
    "Voltcraft",
];

pub enum Form {
    None,
    /// Which battery is in this slot?
    Pick {
        session: String,
        slot: String,
        find: String,
    },
    Add(Box<Add>),
    Edit(Box<Battery>),
    /// What several batteries are used in: their ids, and the text.
    UsedIn(Vec<String>, String),
    /// Batteries that fit together.
    Set(Want),
    Types,
    Type(Box<Model>),
    /// Make stickers.
    Stickers(Sheet),
    /// Really take this charge out of the history?
    Remove(Box<Session>),
}

pub struct Add {
    /// Straight from a slot: exactly one, and it gets this session.
    session: Option<(String, String)>,
    /// Id of the type; empty: a new one.
    model: String,
    new: Model,
    count: i64,
    first: i64,
    fresh: bool,
    bought: String,
    place: String,
    note: String,
}

/// How wide the windows are, and the fields in them. The program itself is never narrower than 800.
const WIDTH: f32 = 640.0;
const FIELD: f32 = 514.0;

fn blank() -> Model {
    Model { id: String::new(), vendor: String::new(), name: String::new(), size: "AA".into(), tech: "NiMH".into(), rated: 2000 }
}

impl Form {
    pub fn add(d: &Data, session: Option<(String, String)>) -> Form {
        let block = session.as_ref().is_some_and(|(_, slot)| slot.as_str() >= "A");
        // most likely the same type as the last battery
        let last = d.batteries.iter().filter(|b| (b.model.size == "9V") == block || session.is_none()).max_by_key(|b| b.no);
        let first = d.batteries.iter().map(|b| b.no).max().unwrap_or(0) + 1;
        let new = Model { size: if block { "9V" } else { "AA" }.into(), rated: if block { 200 } else { 2000 }, ..blank() };
        Form::Add(Box::new(Add {
            session,
            model: last.map(|b| b.model.id.clone()).unwrap_or_default(),
            new,
            count: 1,
            first,
            fresh: false,
            bought: String::new(),
            place: String::new(),
            note: String::new(),
        }))
    }

    /// Without a number: the next ones that are free.
    pub fn stickers(d: &Data, number: Option<i64>) -> Form {
        let next = d.batteries.iter().map(|b| b.no).max().unwrap_or(0) + 1;
        Form::Stickers(Sheet {
            first: number.unwrap_or(next),
            count: if number.is_some() { 1 } else { 24 },
            big: false,
            paper: Paper::A4,
            used: 0,
        })
    }

    pub fn used_in(d: &Data, ids: &BTreeSet<String>) -> Form {
        let all: Vec<&Battery> = d.batteries.iter().filter(|b| ids.contains(&b.id)).collect();
        // what they have in common already
        let same = all.first().filter(|a| all.iter().all(|b| b.place == a.place)).map(|b| b.place.clone());
        Form::UsedIn(all.iter().map(|b| b.id.clone()).collect(), same.unwrap_or_default())
    }

    /// Without a size: the one with the most batteries that are measured and free.
    pub fn set(d: &Data, size: Option<&String>) -> Form {
        let free = |s: &&str| sets::left(&d.batteries, &d.capacities, s).free;
        // of several with as many the first one
        let most = SIZES.into_iter().rev().max_by_key(free).unwrap_or("AA");
        Form::Set(Want { size: size.map_or(most.into(), String::clone), count: 2, used: false })
    }

    pub fn edit(b: &Battery) -> Form {
        Form::Edit(Box::new(b.clone()))
    }
}

/// For a long list: as high as it needs, up to what the program's window has left after the texts and buttons around it.
fn list(ui: &Ui) -> egui::ScrollArea {
    let most = (ui.ctx().content_rect().height() - 300.0).max(160.0);
    // without the minimum it would grow a bit with every frame, and the buttons below would move away from the mouse
    egui::ScrollArea::vertical().max_height(most).min_scrolled_height(most)
}

fn long(m: &Model) -> String {
    format!("{} {}, {}, {} mAh, {}", m.vendor, m.name, m.size, m.rated, tech(&m.tech))
}

fn row(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui)) {
    ui.label(RichText::new(name).color(dim(ui)));
    add(ui);
    ui.end_row();
}

fn grid(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    Grid::new(id).num_columns(2).spacing(vec2(16.0, 10.0)).min_col_width(110.0).show(ui, add);
}

fn line(ui: &mut Ui, text: &mut String, hint: &str) {
    ui.add(TextEdit::singleline(text).hint_text(hint).desired_width(FIELD).margin(vec2(10.0, 6.0)).char_limit(80));
}

fn model_fields(ui: &mut Ui, m: &mut Model) {
    row(ui, "Vendor", |ui| {
        ui.vertical(|ui| {
            line(ui, &mut m.vendor, "e.g. Varta");
            let typed = m.vendor.trim().to_lowercase();
            let fit: Vec<&str> = VENDORS
                .into_iter()
                .filter(|v| !typed.is_empty() && v.to_lowercase().starts_with(&typed) && *v != m.vendor)
                .take(3)
                .collect();
            if !fit.is_empty() {
                ui.horizontal(|ui| {
                    for v in fit {
                        if ui.small_button(v).clicked() {
                            m.vendor = v.into();
                        }
                    }
                });
            }
        });
    });
    row(ui, "Name", |ui| line(ui, &mut m.name, "as printed on it, or empty"));
    row(ui, "Size", |ui| {
        ui.horizontal(|ui| {
            for s in SIZES {
                ui.selectable_value(&mut m.size, s.to_string(), s);
            }
        });
    });
    row(ui, "Capacity", |ui| drop(ui.add(DragValue::new(&mut m.rated).range(1..=20000).suffix(" mAh").speed(10))));
    row(ui, "Technology", |ui| {
        ui.vertical(|ui| {
            ComboBox::from_id_salt("tech").width(FIELD).selected_text(tech(&m.tech)).show_ui(ui, |ui| {
                for t in TECHS {
                    ui.selectable_value(&mut m.tech, t.to_string(), tech(t));
                }
            });
            if m.tech == "Li-ion" {
                ui.set_max_width(FIELD);
                ui.label(RichText::new("Li-ion batteries must never go into this charger! You can keep them in the list, then you are warned when one is in a slot.").small().strong().color(RED));
            }
        });
    });
}

fn condition(ui: &mut Ui, fresh: &mut bool) {
    ui.horizontal(|ui| {
        ui.selectable_value(fresh, false, "used before");
        ui.selectable_value(fresh, true, "brand new");
    });
}

enum Act {
    Stay,
    Close,
    Save,
    Delete,
    Open(Form),
}

/// The buttons at the bottom.
fn foot(ui: &mut Ui, save: Option<&str>, delete: bool, problem: &Option<String>) -> Act {
    let mut act = Act::Stay;
    if let Some(p) = problem {
        ui.label(RichText::new(p).color(RED));
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if delete && ui.button(RichText::new("Delete").color(RED)).clicked() {
            act = Act::Delete;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(s) = save
                && ui.add(strong_button(s)).clicked()
            {
                act = Act::Save;
            }
            if ui.button(if save.is_some() { "Cancel" } else { "Close" }).clicked() {
                act = Act::Close;
            }
        });
    });
    act
}

impl App {
    pub fn forms(&mut self, ui: &mut Ui) {
        let mut form = std::mem::replace(&mut self.form, Form::None);
        if matches!(form, Form::None) {
            return;
        }
        let shown = egui::Modal::new(egui::Id::unique("form"))
            .frame(egui::Frame::popup(ui.style()).corner_radius(14).inner_margin(22))
            .show(ui.ctx(), |ui| {
                // a short question needs less
                ui.set_width(if matches!(form, Form::Remove(_)) { 430.0 } else { WIDTH });
                self.form(ui, &mut form)
            });
        let closed = shown.should_close();
        let mut act = shown.inner;
        if closed && matches!(act, Act::Stay) {
            act = Act::Close;
        }
        self.form = match act {
            Act::Stay => form,
            Act::Open(f) => {
                self.problem = None;
                f
            }
            Act::Close => {
                self.problem = None;
                // types are reached from their list
                if matches!(form, Form::Type(_)) { Form::Types } else { Form::None }
            }
            Act::Save => self.save(form),
            Act::Delete => self.delete(form),
        };
    }

    fn form(&mut self, ui: &mut Ui, form: &mut Form) -> Act {
        let title = |ui: &mut Ui, t: &str| {
            ui.label(RichText::new(t).size(20.0).strong());
            ui.add_space(4.0);
        };
        match form {
            Form::None => Act::Close,
            Form::Pick { session, slot, find } => {
                title(ui, &format!("Which battery is in slot {slot}?"));
                let field =
                    ui.add(TextEdit::singleline(find).hint_text("Number or name").desired_width(f32::INFINITY).margin(vec2(10.0, 6.0)));
                if ui.memory(|m| m.focused().is_none()) {
                    field.request_focus();
                }
                let block = slot.as_str() >= "A";
                let mut fit: Vec<&Battery> =
                    self.data.batteries.iter().filter(|b| !b.retired && (b.model.size == "9V") == block && hit(b, find)).collect();
                // the exact number first
                fit.sort_by_key(|b| b.no.to_string() != find.trim());
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter)).then(|| fit.first().map(|b| b.id.clone())).flatten();
                let mut chosen = enter.map(Some);
                list(ui).show(ui, |ui| {
                    for b in &fit {
                        let text = format!("{}   {}, {}, {} mAh", b.no, label(b), b.model.size, b.model.rated);
                        if ui.add_sized([ui.available_width(), 34.0], egui::Button::new(text).right_text("")).clicked() {
                            chosen = Some(Some(b.id.clone()));
                        }
                    }
                    if fit.is_empty() {
                        ui.label(RichText::new("Nothing found.").color(dim(ui)));
                    }
                });
                let mut act = Act::Stay;
                ui.horizontal(|ui| {
                    if ui.add(strong_button("+ New battery")).clicked() {
                        act = Act::Open(Form::add(&self.data, Some((session.clone(), slot.clone()))));
                    }
                    if ui.button("Unknown").clicked() {
                        chosen = Some(None);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Cancel").clicked() {
                            act = Act::Close;
                        }
                    });
                });
                if let Some(b) = chosen {
                    let id = session.clone();
                    self.act(|s| s.assign(&id, b.as_deref()));
                    return Act::Close;
                }
                act
            }
            Form::Add(a) => {
                title(ui, &a.session.as_ref().map_or("Add batteries".into(), |(_, slot)| format!("New battery in slot {slot}")));
                grid(ui, "add", |ui| {
                    row(ui, "Type", |ui| {
                        let now = self.data.models.iter().find(|m| m.id == a.model).map_or("a new type".into(), long);
                        ComboBox::from_id_salt("model").width(FIELD).truncate().selected_text(now).show_ui(ui, |ui| {
                            for m in &self.data.models {
                                ui.selectable_value(&mut a.model, m.id.clone(), long(m));
                            }
                            ui.selectable_value(&mut a.model, String::new(), "+ a new type");
                        });
                    });
                    if self.data.models.iter().all(|m| m.id != a.model) {
                        model_fields(ui, &mut a.new);
                    }
                    if a.session.is_none() {
                        row(ui, "How many", |ui| drop(ui.add(DragValue::new(&mut a.count).range(1..=100).speed(0.1))));
                    }
                    row(ui, if a.session.is_none() && a.count > 1 { "First number" } else { "Number" }, |ui| {
                        ui.horizontal(|ui| {
                            ui.add(DragValue::new(&mut a.first).range(1..=9999).speed(0.1));
                            let text = if a.count > 1 {
                                format!("to {}, on the stickers", a.first + a.count - 1)
                            } else {
                                "on its sticker".into()
                            };
                            ui.label(RichText::new(text).color(dim(ui)));
                        });
                    });
                    row(ui, "Used in", |ui| line(ui, &mut a.place, "e.g. torch, or empty"));
                    row(ui, "Condition", |ui| condition(ui, &mut a.fresh));
                    row(ui, "Bought", |ui| line(ui, &mut a.bought, "2026 or 2026-12, or empty"));
                    row(ui, "Note", |ui| line(ui, &mut a.note, ""));
                });
                foot(ui, Some("Add"), false, &self.problem)
            }
            Form::Edit(b) => {
                title(ui, &format!("Battery {}", self.data.battery(Some(&b.id)).map_or(b.no, |b| b.no)));
                grid(ui, "edit", |ui| {
                    row(ui, "Type", |ui| {
                        ComboBox::from_id_salt("model").width(FIELD).truncate().selected_text(long(&b.model)).show_ui(ui, |ui| {
                            for m in &self.data.models {
                                ui.selectable_value(&mut b.model, m.clone(), long(m));
                            }
                        });
                    });
                    row(ui, "Number", |ui| drop(ui.add(DragValue::new(&mut b.no).range(1..=9999).speed(0.1))));
                    row(ui, "Used in", |ui| line(ui, &mut b.place, "e.g. torch, or empty"));
                    row(ui, "When added", |ui| condition(ui, &mut b.fresh));
                    row(ui, "Bought", |ui| line(ui, &mut b.bought, "2026 or 2026-12, or empty"));
                    row(ui, "Note", |ui| line(ui, &mut b.note, ""));
                    row(ui, "", |ui| drop(ui.checkbox(&mut b.retired, "Retired: worn out or gone, its history stays")));
                });
                let unused = self.data.sessions.iter().all(|s| s.battery.as_ref() != Some(&b.id));
                foot(ui, Some("Save"), unused, &self.problem)
            }
            Form::UsedIn(ids, place) => {
                let n = ids.len();
                title(ui, &if n == 1 { "Used in".into() } else { format!("Used in, for {n} batteries") });
                let all: Vec<&Battery> = ids.iter().filter_map(|id| self.data.battery(Some(id))).collect();
                let most = (ui.ctx().content_rect().height() - 400.0).max(80.0);
                egui::ScrollArea::vertical().id_salt("which").max_height(most).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for b in &all {
                            let now = if b.place.is_empty() { String::new() } else { format!(" ({})", b.place) };
                            ui.label(RichText::new(b.no.to_string()).strong());
                            ui.label(RichText::new(format!("{}{now}", label(b))).color(dim(ui)));
                            ui.add_space(8.0);
                        }
                    });
                });
                ui.add_space(6.0);
                grid(ui, "used in", |ui| {
                    row(ui, "Used in", |ui| line(ui, place, "e.g. torch, or empty"));
                });
                let known: BTreeSet<&str> = self.data.batteries.iter().map(|b| b.place.trim()).filter(|p| !p.is_empty()).collect();
                if !known.is_empty() {
                    ui.label(RichText::new("Or one of these:").color(dim(ui)));
                    egui::ScrollArea::vertical().id_salt("known").max_height(120.0).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for p in known {
                                if ui.add(chip(place.trim() == p, p)).clicked() {
                                    *place = p.into();
                                }
                            }
                        });
                    });
                }
                if place.trim().is_empty() && all.iter().any(|b| !b.place.is_empty()) {
                    ui.label(RichText::new("Empty: what they are used in now is taken away.").color(ORANGE));
                }
                foot(ui, Some("Save"), false, &self.problem)
            }
            Form::Stickers(s) => {
                title(ui, "Stickers");
                grid(ui, "stickers", |ui| {
                    row(ui, "Numbers", |ui| {
                        ui.horizontal(|ui| {
                            ui.add(DragValue::new(&mut s.first).range(1..=9999).speed(0.1));
                            s.count = s.count.min(10000 - s.first);
                            ui.label(
                                RichText::new(if s.count > 1 { format!("to {}", s.first + s.count - 1) } else { "only".into() })
                                    .color(dim(ui)),
                            );
                        });
                    });
                    row(ui, "How many", |ui| drop(ui.add(DragValue::new(&mut s.count).range(1..=500).speed(0.2))));
                    let (w, h) = s.size();
                    row(ui, "Size", |ui| {
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut s.big, false, "small");
                            ui.selectable_value(&mut s.big, true, "bigger");
                            ui.label(RichText::new(format!("{w:.0} x {h:.0} mm")).color(dim(ui)));
                        });
                    });
                    row(ui, "Paper", |ui| {
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut s.paper, Paper::A4, "A4");
                            ui.selectable_value(&mut s.paper, Paper::Letter, "Letter");
                        });
                    });
                    let (columns, rows) = s.grid();
                    row(ui, "Rows used up", |ui| {
                        ui.horizontal(|ui| {
                            ui.add(DragValue::new(&mut s.used).range(0..=rows - 1).speed(0.1));
                            ui.label(RichText::new(format!("of {rows}, with {columns} each")).color(dim(ui)));
                        });
                    });
                });
                let numbers = s.first..s.first + s.count;
                let taken: Vec<String> = self.data.batteries.iter().filter(|b| numbers.contains(&b.no)).map(|b| b.no.to_string()).collect();
                if !taken.is_empty() && s.count > 1 {
                    ui.label(RichText::new(format!("Already in use: {}", taken.join(", "))).color(ORANGE));
                }
                ui.add_space(2.0);
                let notes = HOW.into_iter().chain([
                    "Measure the line at the bottom of the sheet: it must be 100 mm long.",
                    "Plastic labels last, paper needs clear tape over it. Keep both ends of the battery free.",
                ]);
                for note in notes {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(RichText::new("-").color(dim(ui)));
                        ui.add(egui::Label::new(RichText::new(note).color(dim(ui))).wrap());
                    });
                }
                foot(ui, Some("Make the sheet"), false, &self.problem)
            }
            Form::Remove(s) => {
                title(ui, "Remove this charge?");
                let who =
                    self.data.battery(s.battery.as_deref()).map_or("Unknown battery".into(), |b| format!("Battery {}, {}", b.no, label(b)));
                ui.label(RichText::new(who).strong());
                ui.label(format!(
                    "{}, {}, {}",
                    self.data.dates.when(s.started),
                    s.program.as_deref().unwrap_or("no program"),
                    duration(s.minutes)
                ));
                ui.label(format!("{:.0} mAh in, {:.0} mAh out, {}", s.charged, s.discharged, end(s).0));
                if let Some(c) = s.capacity {
                    ui.label(RichText::new(format!("It has measured the capacity: {c:.0} mAh. The battery loses this result.")).color(RED));
                }
                ui.label(RichText::new("It can be put back from History > Removed.").color(dim(ui)));
                foot(ui, Some("Remove"), false, &self.problem)
            }
            Form::Set(want) => {
                let sizes: Vec<&str> =
                    SIZES.into_iter().filter(|s| *s == want.size || self.data.batteries.iter().any(|b| b.model.size == *s)).collect();
                title(ui, "Find a set");
                ui.label(
                    RichText::new("In a device with several batteries the weakest one is empty first, and the others can damage it. These hold about the same.")
                        .color(dim(ui)),
                );
                ui.add_space(4.0);
                grid(ui, "set", |ui| {
                    row(ui, "Size", |ui| {
                        ui.horizontal(|ui| {
                            for s in sizes {
                                if ui.add(chip(want.size == s, s)).clicked() {
                                    want.size = s.into();
                                }
                            }
                        });
                    });
                    row(ui, "How many", |ui| {
                        ui.horizontal(|ui| {
                            for n in [2, 3, 4, 5, 6, 8, 10] {
                                let r = ui.add(chip(want.count == n, &n.to_string()));
                                r.widget_info(|| {
                                    egui::WidgetInfo::selected(egui::Role::Button, true, want.count == n, format!("{n} batteries"))
                                });
                                if r.clicked() {
                                    want.count = n;
                                }
                            }
                        });
                    });
                    row(ui, "", |ui| drop(ui.checkbox(&mut want.used, "Also those that are used in something")));
                });
                let mut act = Act::Stay;
                let found = sets::find(&self.data.batteries, &self.data.capacities, want);
                let left = sets::left(&self.data.batteries, &self.data.capacities, &want.size);
                // always as high: otherwise the buttons above would move with every click
                let high = (ui.ctx().content_rect().height() - 440.0).clamp(120.0, 340.0);
                egui::ScrollArea::vertical().max_height(high).min_scrolled_height(high).auto_shrink(false).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    if found.is_empty() {
                        let n = left.free + if want.used { left.used } else { 0 };
                        let text = match n {
                            n if n >= want.count => format!("There aren't {} of the same technology.", want.count),
                            0 => format!("No {} battery is measured{}.", want.size, if want.used { "" } else { " and free" }),
                            1 => format!("Only 1 {} battery is measured{}.", want.size, if want.used { "" } else { " and free" }),
                            n => format!("Only {n} {} batteries are measured{}.", want.size, if want.used { "" } else { " and free" }),
                        };
                        ui.label(RichText::new(text).color(ORANGE));
                    }
                    for s in &found {
                        let all: Vec<&Battery> = s.ids.iter().filter_map(|id| self.data.battery(Some(id))).collect();
                        let numbers = all.iter().map(|b| b.no.to_string()).collect::<Vec<_>>();
                        card(ui).inner_margin(12).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_top(|ui| {
                                let width = ui.available_width() - 110.0;
                                ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                                    ui.set_width(width);
                                    ui.spacing_mut().item_spacing.y = 3.0;
                                    ui.label(RichText::new(numbers.join("   ")).size(20.0).strong());
                                    let (color, word) = match s.apart() {
                                        x if x <= sets::GOOD => (GREEN, "they fit well"),
                                        x if x <= sets::FAIR => (ORANGE, "still all right"),
                                        _ => (RED, "too far apart, better don't use them together"),
                                    };
                                    ui.label(RichText::new(format!("{:.0} % apart, {word}", s.apart() * 100.0)).color(color));
                                    let types: BTreeSet<String> = all.iter().map(|b| label(b)).collect();
                                    ui.label(
                                        RichText::new(format!(
                                            "{:.0} to {:.0} mAh, {}",
                                            s.low,
                                            s.high,
                                            types.into_iter().collect::<Vec<_>>().join(" and ")
                                        ))
                                        .color(dim(ui)),
                                    );
                                    let places: BTreeSet<&str> = all.iter().map(|b| b.place.trim()).filter(|p| !p.is_empty()).collect();
                                    if !places.is_empty() {
                                        ui.label(
                                            RichText::new(format!("now in: {}", places.into_iter().collect::<Vec<_>>().join(", ")))
                                                .color(BLUE),
                                        );
                                    }
                                });
                                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                                    let r = ui.button("Take them");
                                    r.widget_info(|| {
                                        egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Take {}", numbers.join(", ")))
                                    });
                                    if r.clicked() {
                                        act = Act::Open(Form::used_in(&self.data, &s.ids.iter().cloned().collect()));
                                    }
                                });
                            });
                        });
                    }
                });
                let mut out = Vec::new();
                if left.unknown > 0 {
                    out.push(format!("{} not measured yet", left.unknown));
                }
                if left.used > 0 && !want.used {
                    out.push(format!("{} used in something", left.used));
                }
                // the line stays, also if there is nothing to say
                let text = if out.is_empty() { " ".into() } else { format!("Left out: {}.", out.join(", ")) };
                ui.label(RichText::new(text).color(dim(ui)));
                match (act, foot(ui, None, false, &self.problem)) {
                    (Act::Stay, a) | (a, _) => a,
                }
            }
            Form::Types => {
                title(ui, "Types");
                ui.label(RichText::new("A type is described once. All batteries of it share the description.").color(dim(ui)));
                let mut act = Act::Stay;
                list(ui).show(ui, |ui| {
                    for m in &self.data.models {
                        if ui.add_sized([ui.available_width(), 34.0], egui::Button::new(long(m)).truncate().right_text("")).clicked() {
                            act = Act::Open(Form::Type(Box::new(m.clone())));
                        }
                    }
                });
                if ui.add(strong_button("+ New type")).clicked() {
                    act = Act::Open(Form::Type(Box::new(blank())));
                }
                match (act, foot(ui, None, false, &self.problem)) {
                    (Act::Stay, a) | (a, _) => a,
                }
            }
            Form::Type(m) => {
                title(ui, if m.id.is_empty() { "New type" } else { "Type" });
                let n = self.data.batteries.iter().filter(|b| b.model.id == m.id).count();
                grid(ui, "type", |ui| model_fields(ui, m));
                if n > 0 {
                    ui.label(
                        RichText::new(format!(
                            "Changes count for {}.",
                            if n == 1 { "the one battery of this type".into() } else { format!("all {n} batteries of this type") }
                        ))
                        .color(dim(ui)),
                    );
                }
                foot(ui, Some("Save"), n == 0 && !m.id.is_empty(), &self.problem)
            }
        }
    }

    fn save(&mut self, form: Form) -> Form {
        match form {
            Form::Stickers(s) => match crate::stickers::open(&s) {
                Ok(_) => {
                    self.problem = None;
                    Form::None
                }
                Err(e) => {
                    self.problem = Some(e);
                    Form::Stickers(s)
                }
            },
            Form::Remove(s) => {
                if self.act(|x| x.remove_session(&s.id, true)).is_none() {
                    return Form::Remove(s);
                }
                self.chosen.retain(|id| *id != s.id);
                self.undo = Some(*s);
                Form::None
            }
            Form::Add(a) => {
                let done = self.act(|s| {
                    let model = if a.model.is_empty() { s.save_model(&a.new)? } else { a.model.clone() };
                    let count = if a.session.is_some() { 1 } else { a.count };
                    let new = s.add(&model, count, a.first, a.fresh, a.bought.trim(), a.place.trim(), a.note.trim())?;
                    if let (Some((session, _)), Some(b)) = (&a.session, new.first()) {
                        s.assign(session, Some(&b.id))?;
                    }
                    Ok(())
                });
                if done.is_some() { Form::None } else { Form::Add(a) }
            }
            Form::Edit(b) => {
                if self.act(|s| s.save_battery(&b)).is_some() {
                    Form::None
                } else {
                    Form::Edit(b)
                }
            }
            Form::UsedIn(ids, place) => {
                if self.act(|s| s.use_in(&ids, place.trim())).is_none() {
                    return Form::UsedIn(ids, place);
                }
                self.ticked.clear();
                self.ticked_last = None;
                Form::None
            }
            Form::Type(m) => {
                if self.act(|s| s.save_model(&m)).is_some() {
                    Form::Types
                } else {
                    Form::Type(m)
                }
            }
            f => f,
        }
    }

    fn delete(&mut self, form: Form) -> Form {
        match form {
            Form::Edit(b) => {
                if self.act(|s| s.delete_battery(&b.id)).is_none() {
                    return Form::Edit(b);
                }
                self.battery = None;
                Form::None
            }
            Form::Type(m) => {
                if self.act(|s| s.delete_model(&m.id)).is_some() {
                    Form::Types
                } else {
                    Form::Type(m)
                }
            }
            f => f,
        }
    }
}
