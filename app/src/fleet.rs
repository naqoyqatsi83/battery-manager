//! All batteries together: how many there are, how good they are, and which types last.
use crate::draw::{self, GREEN, ORANGE, RED, card, dim};
use crate::pages::{Filter, Health, label, percent};
use crate::{App, Data, Page};
use battery_core::store::{Battery, Model, SIZES};
use eframe::egui::{self, Align, Color32, Layout, RichText, Sense, Stroke, Ui, pos2, vec2};
use std::collections::{BTreeMap, HashMap};

/// The parts of a cake, light and dark: none of the colors that say how good something is. In this order also color-blind people
/// can tell neighbours apart, the last one and the first one, too.
const PARTS: [(Color32, Color32); 5] = [
    (Color32::from_rgb(0x25, 0x7d, 0xe0), Color32::from_rgb(0x33, 0x8c, 0xed)),
    (Color32::from_rgb(0xf2, 0xa6, 0x00), Color32::from_rgb(0xd2, 0x8e, 0x05)),
    (Color32::from_rgb(0x00, 0xb8, 0x94), Color32::from_rgb(0x00, 0xa8, 0x88)),
    (Color32::from_rgb(0x6a, 0x4c, 0xe2), Color32::from_rgb(0x98, 0x87, 0xef)),
    (Color32::from_rgb(0xee, 0x7f, 0xac), Color32::from_rgb(0xe2, 0x4d, 0x8b)),
];

/// The batteries of one type.
pub struct Kind {
    pub model: Model,
    pub count: usize,
    /// What the measured ones hold, in parts of the label, the worst first.
    pub parts: Vec<f64>,
}

impl Kind {
    /// Half of them are better, half are worse: a single bad one changes little.
    pub fn middle(&self) -> Option<f64> {
        let n = self.parts.len();
        (n > 0).then(|| (self.parts[(n - 1) / 2] + self.parts[n / 2]) / 2.0)
    }
}

/// Id, number, and what it holds in parts of the label.
type Tile = (String, i64, Option<f64>);

/// Without the retired ones.
pub struct Fleet {
    pub count: usize,
    pub sizes: Vec<(String, usize)>,
    /// The largest first.
    pub vendors: Vec<(String, usize)>,
    /// In the order of `Health::ALL`.
    pub health: [usize; 4],
    /// The best first, those that nobody has measured at the end.
    pub kinds: Vec<Kind>,
    /// For every size the best first.
    pub wall: Vec<(String, Vec<Tile>)>,
}

impl Fleet {
    pub fn new(all: &[Battery], capacities: &HashMap<String, f64>) -> Fleet {
        let all: Vec<&Battery> = all.iter().filter(|b| !b.retired).collect();
        let part = |b: &Battery| Some(capacities.get(&b.id)? / b.model.rated as f64);
        let (mut vendors, mut kinds, mut health) = (BTreeMap::<&str, usize>::new(), BTreeMap::<&str, Kind>::new(), [0; 4]);
        for b in &all {
            *vendors.entry(b.model.vendor.trim()).or_default() += 1;
            if let Some(h) = Health::of(b, capacities) {
                health[h as usize] += 1;
            }
            let kind = kinds.entry(&b.model.id).or_insert_with(|| Kind { model: b.model.clone(), count: 0, parts: Vec::new() });
            kind.count += 1;
            // Li-ion batteries can't be measured by this charger
            kind.parts.extend(part(b).filter(|_| b.model.tech != "Li-ion"));
        }
        let mut vendors: Vec<_> = vendors.into_iter().map(|(v, n)| (v.to_string(), n)).collect();
        vendors.sort_by_key(|v| std::cmp::Reverse(v.1));
        let mut kinds: Vec<Kind> = kinds.into_values().collect();
        kinds.iter_mut().for_each(|k| k.parts.sort_by(f64::total_cmp));
        let name = |k: &Kind| (k.model.vendor.to_lowercase(), k.model.name.to_lowercase(), k.model.size.clone(), k.model.rated);
        // nothing measured is less than anything
        kinds.sort_by(|a, b| b.middle().unwrap_or(-1.0).total_cmp(&a.middle().unwrap_or(-1.0)).then_with(|| name(a).cmp(&name(b))));
        let wall: Vec<_> = SIZES
            .iter()
            .filter_map(|size| {
                let mut some: Vec<_> = all
                    .iter()
                    .filter(|b| b.model.size == *size)
                    .map(|b| (b.id.clone(), b.no, part(b).filter(|_| b.model.tech != "Li-ion")))
                    .collect();
                some.sort_by(|a, b| b.2.unwrap_or(-1.0).total_cmp(&a.2.unwrap_or(-1.0)).then(a.1.cmp(&b.1)));
                (!some.is_empty()).then(|| (size.to_string(), some))
            })
            .collect();
        let sizes = wall.iter().map(|(s, some)| (s.clone(), some.len())).collect();
        Fleet { count: all.len(), sizes, vendors, health, kinds, wall }
    }

    /// How many the charger can measure, and how many it has.
    pub fn measured(&self) -> (usize, usize) {
        let all = self.health.iter().sum();
        (all - self.health[Health::Unknown as usize], all)
    }
}

/// A part of a cake. `open`: what the list shows after a click.
struct Slice {
    name: String,
    count: usize,
    color: Color32,
    more: String,
    open: Option<Filter>,
}

fn color(ui: &Ui, i: usize) -> Color32 {
    PARTS.get(i).map_or(Color32::from_gray(140), |(light, dark)| if ui.visuals().dark_mode { *dark } else { *light })
}

fn grey(ui: &Ui) -> Color32 {
    ui.visuals().text_color().gamma_multiply(0.35)
}

/// Vendors get a color while there are enough of them, the smallest ones share the last part.
fn vendors(ui: &Ui, all: &[(String, usize)]) -> Vec<Slice> {
    let own = if all.len() > PARTS.len() { PARTS.len() - 1 } else { all.len() };
    let mut slices: Vec<Slice> = all[..own]
        .iter()
        .enumerate()
        .map(|(i, (name, count))| Slice {
            name: name.clone(),
            count: *count,
            color: color(ui, i),
            more: String::new(),
            open: Some(Filter::vendor(name)),
        })
        .collect();
    if own < all.len() {
        let more = all[own..].iter().map(|(v, n)| format!("{v} {n}")).collect::<Vec<_>>().join(", ");
        let count = all[own..].iter().map(|x| x.1).sum();
        let open = Some(Filter::others(all[own..].iter().map(|x| x.0.as_str())));
        slices.push(Slice { name: "others".into(), count, color: color(ui, PARTS.len()), more, open });
    }
    slices
}

/// A cake with a hole, and next to it what the parts are. Returns the part that was clicked.
fn cake(ui: &mut Ui, title: &str, slices: &[Slice]) -> Option<usize> {
    const THICK: f32 = 30.0;
    // in a narrow window the names need the room
    let size = if ui.available_width() < 360.0 { 124.0 } else { 150.0 };
    let total: usize = slices.iter().map(|s| s.count).sum();
    let share = |s: &Slice| s.count as f32 / total.max(1) as f32;
    let mut clicked = None;
    ui.label(RichText::new(title).strong());
    ui.horizontal(|ui| {
        let (area, r) = ui.allocate_exact_size(vec2(size, size), Sense::click());
        let (center, radius) = (area.center(), (size - THICK) / 2.0 - 2.0);
        // clockwise from the top
        let under = r.hover_pos().map(|p| p - center).filter(|d| (d.length() - radius).abs() < THICK / 2.0 + 3.0).and_then(|d| {
            let at = d.x.atan2(-d.y).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
            let mut end = 0.0;
            slices.iter().position(|s| {
                end += share(s);
                at < end
            })
        });
        let mut hot = under;
        if let Some(i) = under {
            let can = slices[i].open.is_some();
            if r.clicked() && can {
                clicked = Some(i);
            }
            if can {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.spacing_mut().interact_size.y = 24.0;
            ui.add_space(((size - slices.len() as f32 * 26.0) / 2.0).max(0.0));
            for (i, s) in slices.iter().enumerate() {
                let line = ui.horizontal(|ui| {
                    ui.set_min_height(24.0);
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (dot, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                    ui.painter().rect_filled(dot, 3, s.color);
                    let text = RichText::new(&s.name);
                    let name = egui::Label::new(if hot == Some(i) { text.strong() } else { text }).truncate();
                    // the numbers need their room
                    let width = (ui.available_width() - 76.0).clamp(40.0, 150.0);
                    ui.allocate_ui_with_layout(vec2(width, 24.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.set_min_width(width);
                        ui.add(name);
                    });
                    ui.label(RichText::new(s.count.to_string()).strong());
                    ui.label(RichText::new(format!("{:.0} %", share(s) * 100.0)).color(dim(ui)));
                });
                let sense = if s.open.is_some() { Sense::click() } else { Sense::hover() };
                let mut r = ui.interact(line.response.rect, ui.scope_id().with((title, i)), sense);
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{title}: {}", s.name)));
                if s.open.is_some() {
                    r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
                }
                if r.hovered() {
                    hot = Some(i);
                }
                if r.clicked() {
                    clicked = Some(i);
                }
                if !s.more.is_empty() {
                    r.on_hover_text(&s.more);
                }
            }
        });
        let mut from = 0.0;
        for (i, s) in slices.iter().enumerate() {
            let to = from + share(s);
            // a small gap between the parts, but a thin one is still seen
            let gap = if slices.len() > 1 { (1.0 / radius / std::f32::consts::TAU).min(share(s) / 4.0) } else { 0.0 };
            let (a, b) = (from + gap, to - gap);
            let steps = ((b - a) * 120.0).ceil().max(2.0) as usize;
            let line = (0..=steps)
                .map(|n| {
                    let (sin, cos) = ((a + (b - a) * n as f32 / steps as f32) * std::f32::consts::TAU).sin_cos();
                    center + radius * vec2(sin, -cos)
                })
                .collect();
            let wide = if hot == Some(i) { THICK + 4.0 } else { THICK };
            ui.painter().add(egui::Shape::line(line, Stroke::new(wide, s.color)));
            from = to;
        }
        let ink = ui.visuals().text_color();
        let middle = hot.map_or(total, |i| slices[i].count);
        ui.painter().text(center, egui::Align2::CENTER_CENTER, middle, egui::FontId::proportional(28.0), ink);
    });
    clicked
}

/// A big number that opens the list.
fn tile(ui: &mut Ui, name: &str, number: String, text: &str, color: Option<Color32>, can: bool) -> bool {
    let r = card(ui)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.horizontal(|ui| {
                if let Some(c) = color {
                    let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 5.0, c);
                }
                ui.add(egui::Label::new(RichText::new(name).color(dim(ui))).truncate());
            });
            ui.label(RichText::new(number).size(32.0).strong());
            ui.add(egui::Label::new(RichText::new(text).small().color(dim(ui))).truncate());
        })
        .response;
    if !can {
        return false;
    }
    let r = ui.interact(r.rect, ui.scope_id().with(("tile", name)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Show: {name}")));
    if r.hovered() {
        ui.painter().rect_stroke(r.rect, 12, Stroke::new(1.5, draw::BLUE), egui::StrokeKind::Inside);
    }
    r.clicked()
}

/// From the worst to the best of a type, on a line from 0 to 100 %, and a mark in the middle.
fn range(ui: &mut Ui, k: &Kind, middle: f64) {
    const WIDTH: f32 = 170.0;
    let (r, _) = ui.allocate_exact_size(vec2(WIDTH, 16.0), Sense::hover());
    let x = |part: f64| r.left() + WIDTH * part.clamp(0.0, 1.0) as f32;
    let (color, _) = draw::health(middle);
    let line = |from: f32, to: f32| egui::Rect::from_x_y_ranges(from..=to, r.center().y - 4.0..=r.center().y + 4.0);
    ui.painter().rect_filled(line(r.left(), r.right()), 4, ui.visuals().text_color().gamma_multiply(0.1));
    if let (Some(low), Some(high)) = (k.parts.first(), k.parts.last()) {
        ui.painter().rect_filled(line(x(*low).min(x(*high) - 4.0), x(*high)), 4, color.gamma_multiply(0.55));
    }
    let mark = egui::Rect::from_center_size(pos2(x(middle), r.center().y), vec2(4.0, 16.0));
    ui.painter().rect_filled(mark, 2, color);
}

/// Text on the left, cut off if there is no room, and always as wide.
fn cell(ui: &mut Ui, width: f32, text: RichText) {
    ui.allocate_ui_with_layout(vec2(width, 24.0), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_width(width);
        ui.add(egui::Label::new(text).truncate());
    });
}

impl App {
    pub fn fleet(&mut self, ui: &mut Ui) {
        let f = Fleet::new(&self.data.batteries, &self.data.capacities);
        if f.count == 0 {
            ui.label(RichText::new("No batteries yet. When there are some, this page tells how they are doing.").color(dim(ui)));
            return;
        }
        let mut open = None;
        ui.spacing_mut().item_spacing.y = 12.0;
        let (measured, can) = f.measured();
        let [good, weak, worn, unknown] = f.health;
        let now = crate::work::now();
        let again = self.data.batteries.iter().filter(|b| self.data.due.now(b, now)).count();
        // in a narrow window there is no room for more words
        let (share, done) = if ui.available_width() < 900.0 { ("", "done") } else { (" of the measured", "are measured") };
        ui.columns(5, |c| {
            let away = self.data.batteries.len() - f.count;
            let text = if away > 0 { format!("and {away} retired") } else { "in use or waiting".into() };
            if tile(&mut c[0], "Batteries", f.count.to_string(), &text, None, true) {
                open = Some(Filter::active());
            }
            let of = |n: usize| if measured > 0 { format!("{}{share}", percent(n as f64 / measured as f64)) } else { "-".into() };
            if tile(&mut c[1], "Good", good.to_string(), &of(good), Some(GREEN), good > 0) {
                open = Some(Filter::health(Health::Good));
            }
            if tile(&mut c[2], "Weak", weak.to_string(), &of(weak), Some(ORANGE), weak > 0) {
                open = Some(Filter::health(Health::Weak));
            }
            if tile(&mut c[3], "Worn out", worn.to_string(), &of(worn), Some(RED), worn > 0) {
                open = Some(Filter::health(Health::Worn));
            }
            let text = match (unknown, again) {
                (0, 0) => "all are measured".into(),
                (_, 0) => format!("{measured} of {can} {done}"),
                (0, _) => "measured long ago".into(),
                _ => format!("{unknown} new, {again} again"),
            };
            let grey = grey(&c[4]);
            if tile(&mut c[4], "To measure", (unknown + again).to_string(), &text, Some(grey), unknown + again > 0) {
                open = Some(Filter::due());
            }
        });

        let sizes: Vec<Slice> = f
            .sizes
            .iter()
            .map(|(name, count)| Slice {
                name: name.clone(),
                count: *count,
                // the same size has always the same color
                color: color(ui, SIZES.iter().position(|s| s == name).unwrap_or(PARTS.len())),
                more: String::new(),
                open: Some(Filter::size(name)),
            })
            .collect();
        let vendors = vendors(ui, &f.vendors);
        ui.columns(2, |c| {
            for (ui, (title, slices)) in c.iter_mut().zip([("Sizes", sizes), ("Vendors", vendors)]) {
                card(ui).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    // both are as high, also with a part for the others
                    ui.set_min_height(if ui.available_width() < 360.0 { 160.0 } else { 186.0 });
                    if let Some(i) = cake(ui, title, &slices) {
                        open = slices.into_iter().nth(i).and_then(|s| s.open);
                    }
                });
            }
        });

        if can > 0 {
            card(ui).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Health").strong());
                open = parts(ui, [good, weak, worn, unknown]).map(Filter::health).or(open.take());
            });
        }
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Types, the best first").strong());
            open = kinds(ui, &f.kinds).or(open.take());
        });
        let mut one = None;
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Every single one").strong());
            one = wall(ui, &f.wall, &self.data);
        });
        if let Some(filter) = open {
            self.go(Page::Batteries);
            self.find.clear();
            self.filter = filter;
        } else if one.is_some() {
            self.battery = one;
        }
    }
}

/// One line for all that can be measured, and below it what its parts are.
fn parts(ui: &mut Ui, counts: [usize; 4]) -> Option<Health> {
    let total: usize = counts.iter().sum();
    let colors = [GREEN, ORANGE, RED, grey(ui)];
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
    let some = counts.iter().filter(|n| **n > 0).count();
    let room = r.width() - 2.0 * (some.max(1) - 1) as f32;
    let mut x = r.left();
    let mut clicked = None;
    for ((n, color), h) in counts.into_iter().zip(colors).zip(Health::ALL) {
        if n > 0 {
            let part = egui::Rect::from_min_size(pos2(x, r.top()), vec2(room * n as f32 / total as f32, r.height()));
            ui.painter().rect_filled(part, 4, color);
            x = part.right() + 2.0;
            let r = ui.interact(part, ui.scope_id().with(("part", h as u8)), Sense::click());
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{}: {n}", h.name())).clicked() {
                clicked = Some(h);
            }
        }
    }
    ui.horizontal_wrapped(|ui| {
        let text = ["80 % and more", "60 to 80 %", "less than 60 %", ""];
        for (((n, color), h), text) in counts.into_iter().zip(colors).zip(Health::ALL).zip(text) {
            let text = if text.is_empty() { h.name().into() } else { format!("{}, {text}", h.name()) };
            // together on one line, whatever the width is
            let width = 60.0 + ui.painter().layout_no_wrap(text.clone(), egui::TextStyle::Body.resolve(ui.style()), color).size().x;
            ui.allocate_ui_with_layout(vec2(width, 24.0), Layout::left_to_right(Align::Center), |ui| {
                let (dot, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                ui.painter().rect_filled(dot, 3, color);
                ui.label(RichText::new(n.to_string()).strong());
                ui.label(RichText::new(text).color(dim(ui)));
            });
        }
    });
    clicked
}

fn kinds(ui: &mut Ui, all: &[Kind]) -> Option<Filter> {
    let mut open = None;
    ui.spacing_mut().item_spacing.y = 0.0;
    let name = (ui.available_width() - 480.0).clamp(180.0, 420.0);
    ui.horizontal(|ui| {
        for (title, width) in [("Type", name), ("Measured", 90.0), ("From the worst to the best, with the middle", 300.0)] {
            cell(ui, width, RichText::new(title).small().color(dim(ui)));
        }
    });
    for k in all {
        let m = &k.model;
        let text = format!("{} {}", m.vendor, m.name);
        // below the texts, so that it doesn't hide them
        let back = ui.painter().add(egui::Shape::Noop);
        let r = ui
            .horizontal(|ui| {
                ui.set_min_size(vec2(ui.available_width(), 34.0));
                ui.allocate_ui_with_layout(vec2(name, 34.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_min_width(name);
                    let after = RichText::new(format!("{}, {} mAh", m.size, m.rated)).small().color(dim(ui));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(after);
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(text.trim()).truncate()));
                    });
                });
                if m.tech == "Li-ion" {
                    cell(ui, 90.0, RichText::new(k.count.to_string()));
                    ui.label(RichText::new("not for this charger").color(dim(ui)));
                    return;
                }
                cell(ui, 90.0, RichText::new(format!("{} of {}", k.parts.len(), k.count)));
                let (Some(middle), Some(low), Some(high)) = (k.middle(), k.parts.first(), k.parts.last()) else {
                    ui.label(RichText::new("nothing measured yet").color(dim(ui)));
                    return;
                };
                range(ui, k, middle);
                cell(ui, 46.0, RichText::new(percent(middle)).strong());
                if k.parts.len() > 1 {
                    ui.label(RichText::new(format!("{} to {}", percent(*low).trim_end_matches(" %"), percent(*high))).color(dim(ui)));
                }
            })
            .response;
        let r = ui.interact(r.rect, ui.scope_id().with(("kind", &m.id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Type: {} {} {}", text.trim(), m.size, m.rated)));
        if r.hovered() {
            ui.painter().set(back, egui::Shape::rect_filled(r.rect.expand2(vec2(6.0, 0.0)), 6, draw::BLUE.gamma_multiply(0.15)));
        }
        if r.clicked() {
            open = Some(Filter::model(&m.id));
        }
    }
    ui.add_space(6.0);
    let text = "Age and use count as much as the type: a low number doesn't have to be the vendor's fault, and one or two measured batteries say little about the others.";
    ui.label(RichText::new(text).small().color(dim(ui)));
    open
}

/// A small tile for every battery. Returns the one that was clicked.
fn wall(ui: &mut Ui, all: &[(String, Vec<Tile>)], data: &Data) -> Option<String> {
    let mut clicked = None;
    let ink = ui.visuals().text_color();
    for (size, some) in all {
        ui.label(RichText::new(size).small().color(dim(ui)));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (id, no, part) in some {
                let (area, r) = ui.allocate_exact_size(vec2(54.0, 44.0), Sense::click());
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Battery {no}")));
                let color = part.map_or(grey(ui), |p| draw::health(p).0);
                let p = ui.painter();
                let edge = Stroke::new(if r.hovered() { 2.5 } else { 1.0 }, color);
                p.rect(area, 7, color.gamma_multiply(if part.is_some() { 0.28 } else { 0.1 }), edge, egui::StrokeKind::Inside);
                let at = |y: f32| area.center() + vec2(0.0, y);
                p.text(at(-7.0), egui::Align2::CENTER_CENTER, no, egui::FontId::proportional(15.5), ink);
                let text = part.map_or("?".into(), percent);
                p.text(at(10.0), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(12.0), ink.gamma_multiply(0.75));
                if r.clicked() {
                    clicked = Some(id.clone());
                }
                r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_ui(|ui| {
                    let Some(b) = data.battery(Some(id)) else { return };
                    ui.label(RichText::new(format!("{no}: {}, {} mAh", label(b), b.model.rated)).strong());
                    ui.label(match data.capacities.get(id).filter(|_| part.is_some()) {
                        Some(c) => format!("holds {c:.0} mAh"),
                        None if b.model.tech == "Li-ion" => "not for this charger".into(),
                        None => "not measured yet".into(),
                    });
                    if !b.place.is_empty() {
                        ui.label(RichText::new(format!("used in: {}", b.place)).color(dim(ui)));
                    }
                });
            }
        });
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counting() {
        let one = |no: i64, vendor: &str, size: &str, tech: &str, retired: bool| {
            let id = format!("{vendor}{size}{tech}");
            let model = Model { id, vendor: vendor.into(), name: "X".into(), size: size.into(), tech: tech.into(), rated: 1000 };
            let text = String::new;
            Battery { id: no.to_string(), no, model, bought: text(), place: text(), note: text(), fresh: false, retired }
        };
        let all = [
            one(1, "Acme", "AAA", "NiMH", false),
            one(2, "Acme", "AAA", "NiMH", false),
            one(3, "Acme", "AAA", "NiMH", false),
            one(4, "Volt", "AA", "NiMH", false),
            one(5, "Volt", "AA", "NiMH", true),
            one(6, "Volt", "AA", "Li-ion", false),
            one(7, "Zed", "AA", "NiMH", false),
        ];
        let known = [("1", 500.0), ("2", 900.0), ("3", 700.0), ("4", 800.0), ("5", 100.0), ("6", 100.0)];
        let f = Fleet::new(&all, &known.map(|(id, c)| (id.to_string(), c)).into());
        assert_eq!((f.count, f.measured()), (6, (4, 5)));
        assert_eq!(f.sizes, [("AA".into(), 3), ("AAA".into(), 3)]);
        assert_eq!(f.vendors, [("Acme".into(), 3), ("Volt".into(), 2), ("Zed".into(), 1)]);
        // exactly 80 % is good, and the Li-ion battery is in no part
        assert_eq!(f.health, [2, 1, 1, 1]);
        let kinds: Vec<_> = f.kinds.iter().map(|k| (&*k.model.vendor, k.count, k.parts.len(), k.middle())).collect();
        assert_eq!(kinds, [("Volt", 1, 1, Some(0.8)), ("Acme", 3, 3, Some(0.7)), ("Volt", 1, 0, None), ("Zed", 1, 0, None)]);
        assert_eq!(f.wall[1].1.iter().map(|x| x.1).collect::<Vec<_>>(), [2, 3, 1]);
        assert_eq!(Kind { model: all[0].model.clone(), count: 2, parts: vec![0.4, 0.8] }.middle().map(|m| (m * 10.0).round()), Some(6.0));
        assert_eq!(Fleet::new(&[], &HashMap::new()).measured(), (0, 0));
    }
}
