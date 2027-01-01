//! Colors, batteries and curves.
use battery_core::store::{EMPTY, FIRST, Sample, Session};
use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use egui_plot::{Line, Plot, PlotPoints, Points};
use serde_json::{Value, json};

pub const GREEN: Color32 = Color32::from_rgb(52, 178, 96);
pub const BLUE: Color32 = Color32::from_rgb(64, 148, 232);
pub const ORANGE: Color32 = Color32::from_rgb(236, 138, 52);
pub const RED: Color32 = Color32::from_rgb(222, 72, 72);

pub fn style(ctx: &egui::Context) {
    ctx.all_styles_mut(|s| {
        use egui::{FontFamily::Proportional, TextStyle::*};
        s.text_styles = [(Small, 13.0), (Body, 15.5), (Button, 15.5), (Heading, 24.0)]
            .map(|(t, size)| (t, FontId::new(size, Proportional)))
            .into_iter()
            .chain([(Monospace, FontId::monospace(14.0))])
            .collect();
        s.spacing.item_spacing = vec2(10.0, 8.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.combo_width = 120.0;
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        if v.dark_mode {
            v.panel_fill = Color32::from_rgb(20, 22, 26);
            v.window_fill = Color32::from_rgb(33, 36, 42);
            v.faint_bg_color = Color32::from_rgb(31, 34, 40);
            v.extreme_bg_color = Color32::from_rgb(14, 15, 18);
            v.override_text_color = Some(Color32::from_rgb(232, 235, 239));
        } else {
            v.panel_fill = Color32::from_rgb(244, 245, 247);
            v.window_fill = Color32::WHITE;
            v.faint_bg_color = Color32::WHITE;
            v.override_text_color = Some(Color32::from_rgb(28, 31, 36));
        }
        v.selection.bg_fill = BLUE.gamma_multiply(if v.dark_mode { 0.55 } else { 0.35 });
        v.window_corner_radius = CornerRadius::same(14);
        for w in
            [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open]
        {
            w.corner_radius = CornerRadius::same(8);
        }
    });
}

pub fn dim(ui: &Ui) -> Color32 {
    ui.visuals().text_color().gamma_multiply(0.62)
}

/// A rounded surface that belongs together.
pub fn card(ui: &Ui) -> egui::Frame {
    let line = if ui.visuals().dark_mode { Color32::from_rgb(46, 50, 58) } else { Color32::from_rgb(224, 227, 232) };
    egui::Frame::new().fill(ui.visuals().faint_bg_color).stroke(Stroke::new(1.0, line)).corner_radius(12).inner_margin(16)
}

pub fn strong_button(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).color(Color32::WHITE).strong()).fill(Color32::from_rgb(38, 116, 200))
}

/// A battery standing upright, filled up to `level` (0 to 1).
pub fn battery(ui: &Ui, area: Rect, level: f32, color: Color32, block: bool, moving: f32) {
    let p = ui.painter();
    let line = Stroke::new(2.0, ui.visuals().text_color().gamma_multiply(0.45));
    let cap = area.height() * 0.06;
    let body = Rect::from_min_max(area.min + vec2(0.0, cap), area.max);
    let w = area.width();
    // the poles: one in the middle, or two on a 9 V block
    let poles: &[(f32, f32)] = if block { &[(0.27, 0.24), (0.73, 0.3)] } else { &[(0.5, 0.4)] };
    for &(x, width) in poles {
        let r = Rect::from_center_size(pos2(area.left() + w * x, area.top() + cap * 0.5 + 1.0), vec2(w * width, cap));
        p.rect_filled(r, CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, line.color);
    }
    p.rect(body, 9, ui.visuals().extreme_bg_color, line, StrokeKind::Inside);
    let inside = body.shrink(5.0);
    let full = Rect::from_min_max(pos2(inside.left(), inside.bottom() - inside.height() * level.clamp(0.0, 1.0)), inside.max);
    if full.height() > 2.0 {
        p.rect_filled(full, 5, color);
        // a light band that wanders up while charging and down while discharging
        if moving != 0.0 {
            let t = (ui.input(|i| i.time) as f32 * 0.45).fract();
            let y = if moving > 0.0 { full.bottom() - t * full.height() } else { full.top() + t * full.height() };
            let band = Rect::from_center_size(pos2(full.center().x, y), vec2(full.width(), 14.0)).intersect(full);
            p.rect_filled(band, 4, Color32::from_white_alpha((46.0 * (1.0 - (2.0 * t - 1.0).abs())) as u8));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        }
    }
}

/// A flat bar for lists.
pub fn bar(ui: &mut Ui, part: f32, color: Color32, width: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(width, 8.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 4, ui.visuals().extreme_bg_color);
    let r = Rect::from_min_size(r.min, vec2(width * part.clamp(0.0, 1.0), 8.0));
    ui.painter().rect_filled(r, 4, color);
}

pub fn health(part: f64) -> (Color32, &'static str) {
    if part >= 0.8 {
        (GREEN, "good")
    } else if part >= 0.6 {
        (ORANGE, "weak")
    } else {
        (RED, "worn out")
    }
}

/// How past dates are written, chosen in the settings of each computer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dates {
    #[default]
    Words,
    Seconds,
    Iso,
    Dots,
    Slashes,
    American,
}

fn local(t: f64) -> Option<chrono::DateTime<chrono::Local>> {
    Some(chrono::DateTime::from_timestamp(t as i64, 0)?.with_timezone(&chrono::Local))
}

impl Dates {
    pub const ALL: [Dates; 6] = [Dates::Words, Dates::Seconds, Dates::Iso, Dates::Dots, Dates::Slashes, Dates::American];

    /// The name in the settings, and the formats of the day and of the time.
    fn parts(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Dates::Words => ("words", "%-d %b %Y", "%H:%M"),
            Dates::Seconds => ("seconds", "%Y-%m-%d", "%H:%M:%S"),
            Dates::Iso => ("iso", "%Y-%m-%d", "%H:%M"),
            Dates::Dots => ("dots", "%d.%m.%Y", "%H:%M"),
            Dates::Slashes => ("slashes", "%d/%m/%Y", "%H:%M"),
            Dates::American => ("american", "%m/%d/%Y", "%-I:%M %p"),
        }
    }
    pub fn name(self) -> &'static str {
        self.parts().0
    }
    /// The usual one if there is no such name.
    pub fn named(name: &str) -> Dates {
        Dates::ALL.into_iter().find(|d| d.name() == name).unwrap_or_default()
    }
    pub fn when(self, t: f64) -> String {
        let Some(d) = local(t) else { return "?".into() };
        let (_, day, time) = self.parts();
        if self != Dates::Words {
            return d.format(&format!("{day} {time}")).to_string();
        }
        let days = (chrono::Local::now().date_naive() - d.date_naive()).num_days();
        match days {
            0 => d.format("today, %H:%M").to_string(),
            1 => d.format("yesterday, %H:%M").to_string(),
            2..=300 => d.format("%-d %b, %H:%M").to_string(),
            _ => d.format(day).to_string(),
        }
    }
    pub fn day(self, t: f64) -> String {
        local(t).map(|d| d.format(self.parts().1).to_string()).unwrap_or_default()
    }
    /// A moment of a curve.
    fn moment(self, t: f64) -> String {
        if self == Dates::Words { clock(t) } else { self.when(t) }
    }
    /// Room for the longest one in a list.
    pub fn width(self) -> f32 {
        match self {
            Dates::Words => 125.0,
            Dates::Seconds | Dates::American => 160.0,
            _ => 135.0,
        }
    }
}

/// A time in the next days.
pub fn clock(t: f64) -> String {
    let Some(d) = local(t) else { return "?".into() };
    d.format(if d.date_naive() == chrono::Local::now().date_naive() { "%H:%M" } else { "%a %H:%M" }).to_string()
}

pub fn duration(minutes: i64) -> String {
    if minutes < 60 { format!("{minutes} min") } else { format!("{}:{:02} h", minutes / 60, minutes % 60) }
}

/// Title with unit and digits, the colored words beside it, and the lines with name and the color of every point.
type One<'a> = (&'a str, &'a str, usize, Vec<(&'a str, Color32)>, Vec<(&'a str, &'a [[f64; 2]], &'a [Color32])>);

/// The curves of one charge.
pub struct Curves {
    pub session: String,
    /// The time of the last packet that is in them.
    pub seen: f64,
    started: f64,
    /// To look at all of it: not too many points, and calm.
    whole: Lines,
    /// To look closely: everything that was recorded, as it was.
    exact: Lines,
}

/// Every line has a point for every moment.
struct Lines {
    flow: Vec<char>,
    volts: Vec<[f64; 2]>,
    amps: Vec<[f64; 2]>,
    charged: Vec<[f64; 2]>,
    discharged: Vec<[f64; 2]>,
    /// So many points at the start belong to an empty battery before its charge. They would squeeze the rest of the voltage
    /// into a flat line, so they are only told in words.
    skip: usize,
}

/// Of a current in A. A 9 V block gets only some hundredths.
pub fn digits(block: bool) -> usize {
    if block { 3 } else { 2 }
}

pub fn amps(a: f64, block: bool) -> String {
    format!("{a:.*} A", digits(block))
}

/// With fewer recorded points in view than this there is room for all of them.
const CLOSE: usize = 200;
/// Nobody needs to see less than half a minute, in hours.
const SHORTEST: f64 = 0.5 / 60.0;

/// In its first minutes the charger often says a lower and a higher current in turn, with every packet. The mAh it counts fit
/// the middle of both, and drawn as they are they make a solid area. A single peak stays.
fn calm(all: &[Sample]) -> Vec<Sample> {
    let near = |a: &Sample, b: &Sample| a.mode == b.mode && b.t - a.t < 60.0;
    let turns = |i: usize| {
        i > 0 && i + 1 < all.len() && near(&all[i - 1], &all[i]) && near(&all[i], &all[i + 1]) && {
            (all[i].a - all[i - 1].a) * (all[i].a - all[i + 1].a) > 0.0
        }
    };
    let one = |i: usize| {
        let mut x = all[i].clone();
        if turns(i) && (turns(i - 1) || turns(i + 1)) {
            x.a = (all[i - 1].a + 2.0 * all[i].a + all[i + 1].a) / 4.0;
        }
        x
    };
    (0..all.len()).map(one).collect()
}

/// Not more than about so many points of a curve, calm, and with its peaks.
fn few(all: &[Sample], most: usize) -> Vec<Sample> {
    let calm = calm(all);
    let step = all.len().div_ceil(most).max(1);
    // the highest and lowest points are marked with their values, so they must not be left out
    let ends: Vec<usize> = [|x: &Sample| x.v, |x: &Sample| x.a, |x: &Sample| x.charged, |x: &Sample| x.discharged]
        .iter()
        .flat_map(|f| ends(calm.iter().map(f)))
        .flatten()
        .collect();
    calm.into_iter().enumerate().filter(|(i, _)| i % step == 0 || i + 1 == all.len() || ends.contains(i)).map(|(_, x)| x).collect()
}

/// So many points at the start belong to an empty battery before its charge.
fn empty_start(s: &Session, some: &[Sample]) -> usize {
    let low = |x: &Sample| x.t < s.started + FIRST && x.v < EMPTY && x.mode == "Charging";
    let skip = some.iter().rposition(low).map_or(0, |i| i + 1);
    if some.get(skip).is_some_and(|x| x.v >= EMPTY) { skip } else { 0 }
}

/// The curves for the phone, all of them or only from one second to another. It takes no messages longer than 8 KB, so there
/// are not many points, and whole numbers: mV, mA, mAh, and seconds since the start.
/// What happens at this moment: i(nto the battery), o(ut of it), r(eady), e(mpty, after DISCHARGE), or nothing of that.
fn flow(s: &Session, x: &Sample) -> char {
    match &*x.mode {
        "Charging" => 'i',
        "Discharging" => 'o',
        "Ready" if s.program.as_deref() == Some("Discharge") => 'e',
        "Ready" => 'r',
        _ => '-',
    }
}

fn word(flow: char) -> &'static str {
    match flow {
        'i' => "charging",
        'o' => "discharging",
        'r' => "ready",
        'e' => "empty",
        _ => "waiting",
    }
}

/// Green after the end: there one sees how the voltage settles, and whether a battery loses its charge.
fn ink(flow: char) -> Color32 {
    match flow {
        'o' | 'e' => ORANGE,
        'r' => GREEN,
        _ => BLUE,
    }
}

pub fn for_phone(s: &Session, all: &[Sample], view: Option<(f64, f64)>, now: f64) -> Value {
    const MOST: usize = 240;
    let Some(last) = all.last() else { return json!({}) };
    let part = match view {
        None => all,
        Some((from, to)) => {
            let from = all.partition_point(|x| x.t < s.started + from).saturating_sub(1);
            let to = (all.partition_point(|x| x.t <= s.started + to) + 1).min(all.len());
            &all[from..to.max(from)]
        }
    };
    // looking closely, everything as it was recorded
    let exact = view.is_some() && part.len() <= MOST;
    let some = if exact { part.to_vec() } else { few(part, MOST) };
    let line = |f: fn(&Sample) -> f64| some.iter().map(|x| f(x).round() as i64).collect::<Vec<_>>();
    json!({
        "id": s.id,
        "ago": (now - s.started).round() as i64,
        "end": (last.t - s.started).round() as i64,
        "view": view.map(|(from, to)| [from, to]),
        "at": some.iter().map(|x| (x.t - s.started).round() as i64).collect::<Vec<_>>(),
        "v": line(|x| x.v * 1000.0),
        "a": line(|x| x.a * 1000.0),
        "in": line(|x| x.charged),
        "out": line(|x| x.discharged),
        "flow": some.iter().map(|x| flow(s, x)).collect::<String>(),
        "skip": if exact { 0 } else { empty_start(s, &some) },
    })
}

impl Lines {
    fn new(s: &Session, some: &[Sample]) -> Lines {
        let line = |f: fn(&Sample) -> f64| some.iter().map(|x| [(x.t - s.started) / 3600.0, f(x)]).collect::<Vec<_>>();
        Lines {
            flow: some.iter().map(|x| flow(s, x)).collect(),
            volts: line(|x| x.v),
            amps: line(|x| x.a),
            charged: line(|x| x.charged),
            discharged: line(|x| x.discharged),
            skip: empty_start(s, some),
        }
    }

    /// The points from one hour to another.
    fn between(&self, (from, to): (f64, f64)) -> std::ops::Range<usize> {
        self.volts.partition_point(|p| p[0] < from)..self.volts.partition_point(|p| p[0] <= to)
    }
}

impl Curves {
    pub fn new(s: &Session, all: &[Sample]) -> Curves {
        Curves { session: s.id.clone(), seen: s.seen, started: s.started, whole: Lines::new(s, &few(all, 1500)), exact: Lines::new(s, all) }
    }

    /// The lines for these hours, and which points of them.
    fn lines(&self, view: Option<(f64, f64)>) -> (&Lines, std::ops::Range<usize>) {
        let Some(view) = view else { return (&self.whole, 0..self.whole.volts.len()) };
        let close = self.exact.between(view).len() < CLOSE;
        let lines = if close { &self.exact } else { &self.whole };
        let part = lines.between(view);
        // one more at both ends, so that the line doesn't end before the edge
        (lines, part.start.saturating_sub(1)..(part.end + 1).min(lines.volts.len()))
    }

    pub fn show(&self, ui: &mut Ui, dates: Dates) {
        if self.whole.volts.len() < 2 {
            ui.label(RichText::new("The curves start in a few seconds.").color(dim(ui)));
            return;
        }
        let wide = ui.available_width() > 760.0;
        // the moment under the mouse: the plot that has it tells the others, they show it in the next picture
        let id = egui::Id::unique(("moment", &self.session));
        let moment: Option<f64> = ui.data(|d| d.get_temp(id));
        let hovered = std::cell::Cell::new(None);
        // the hours in view, the same in all three; none: all of them
        let (seen, from) = (egui::Id::unique(("view", &self.session)), egui::Id::unique(("from", &self.session)));
        let view: Option<(f64, f64)> = ui.data(|d| d.get_temp(seen));
        let wanted = std::cell::Cell::new(view);
        let (l, part) = self.lines(view);
        // looking closely, nothing is left out
        let skip = if std::ptr::eq(l, &self.exact) { 0 } else { l.skip.saturating_sub(part.start) };
        let (first, last) = (l.volts[0][0], l.volts[l.volts.len() - 1][0]);
        // voltage and current have the colors of the capacity: into the battery, or out of it. Then green
        let flow: Vec<Color32> = l.flow[part.clone()].iter().map(|f| ink(*f)).collect();
        let (blue, orange) = (vec![BLUE; flow.len()], vec![ORANGE; flow.len()]);
        let words = [("in", BLUE), ("out", ORANGE)];
        let flows = words.into_iter().filter(|w| flow.contains(&w.1)).collect();
        let what = [("charging", BLUE), ("discharging", ORANGE), ("ready", GREEN)];
        let mut what: Vec<_> = what.into_iter().filter(|w| flow.contains(&w.1)).collect();
        let low = l.volts[..l.skip].iter().map(|p| p[1]).fold(f64::MAX, f64::min);
        let start = format!("from {low:.2} V at the start");
        what.extend((skip > 0).then_some((&*start, BLUE)));
        let plots: [One; 3] = [
            ("Voltage", "V", 3, what, vec![("", &l.volts[part.clone()], &flow)]),
            ("Current", "A", digits(l.amps.iter().all(|p| p[1] < 0.1)), flows, vec![("", &l.amps[part.clone()], &flow)]),
            (
                "Capacity",
                "mAh",
                0,
                words.to_vec(),
                vec![("in", &l.charged[part.clone()], &blue), ("out", &l.discharged[part.clone()], &orange)],
            ),
        ];
        let one = |ui: &mut Ui, (title, unit, digits, words, lines): &One| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{title}, {unit}")).strong());
                for (word, color) in words {
                    ui.label(RichText::new(*word).color(*color));
                }
            });
            let from_zero = *unit != "V";
            let skip = if from_zero { 0 } else { skip };
            let all = || lines.iter().flat_map(|l| l.1[skip..].iter().map(|p| p[1]));
            let (low, high) = (all().fold(f64::MAX, f64::min), all().fold(f64::MIN, f64::max));
            let mut empty = plot(ui, (title, &self.session), from_zero, hours).x_grid_spacer(moments).include_y(room(low, high, from_zero));
            if !from_zero {
                empty = empty.include_y(room(high, low, false));
            }
            let edge = (last - first) * 0.04;
            let (left, right) = view.unwrap_or((first - edge, last + edge));
            let shown = empty.show(ui, |p| {
                p.set_plot_bounds_x(left..=right);
                for (name, points, colors) in lines {
                    for (part, color) in parts(&colors[skip..]) {
                        let line = Line::new(*name, PlotPoints::from(points[skip..][part].to_vec())).color(color).width(2.0);
                        // no bands for crowded points: they also fill the hours in which nobody listened
                        p.line(line.allow_band(false));
                    }
                }
            });
            let points: Vec<_> = lines.iter().map(|(_, points, colors)| (&points[skip..], &colors[skip..])).collect();
            marks(ui, &shown.transform, &points, *digits);
            let hour = |at: Pos2| shown.transform.value_from_position(at).x.clamp(first, last);
            if let Some(at) = shown.response.hover_pos() {
                hovered.set(Some(hour(at)));
                // with Ctrl; the wheel alone scrolls the page
                let zoom = f64::from(ui.input(|i| i.zoom_delta()));
                if zoom != 1.0 {
                    let (a, b) = view.unwrap_or((first, last));
                    let (at, size) = (hour(at), ((b - a) / zoom).max(SHORTEST));
                    let a = (at - (at - a) * size / (b - a)).max(first);
                    wanted.set((size < last - first).then_some((a, (a + size).min(last))));
                }
            }
            // drag over the part that is wanted. When it is there already, a drag moves it, and Shift chooses a smaller one
            let choosing = view.is_none() || ui.input(|i| i.modifiers.shift);
            if choosing
                && shown.response.drag_started()
                && let Some(at) = ui.input(|i| i.pointer.press_origin())
            {
                ui.data_mut(|d| d.insert_temp(from, hour(at)));
            }
            if let Some(at) = shown.response.interact_pointer_pos()
                && let Some(a) = ui.data(|d| d.get_temp::<f64>(from))
            {
                let (a, b) = (a.min(hour(at)), a.max(hour(at)));
                if shown.response.drag_stopped() {
                    ui.data_mut(|d| d.remove::<f64>(from));
                    if b - a >= SHORTEST {
                        wanted.set(Some((a, b)));
                    }
                } else if shown.response.dragged() {
                    let x = |hour: f64| shown.transform.position_from_point(&[hour, 0.0].into()).x;
                    let area = Rect::from_x_y_ranges(x(a)..=x(b), shown.transform.frame().y_range());
                    ui.painter().rect_filled(area, 0, BLUE.gamma_multiply(0.25));
                }
            } else if let Some((a, b)) = view {
                if shown.response.dragged() {
                    let by = f64::from(shown.response.drag_delta().x / shown.transform.frame().width()) * (b - a);
                    let size = b - a;
                    let a = (a - by).min(last - size).max(first);
                    if by != 0.0 {
                        wanted.set(Some((a, a + size)));
                    }
                }
                if !choosing {
                    shown.response.clone().on_hover_and_drag_cursor(egui::CursorIcon::Grab);
                }
            }
            if shown.response.double_clicked() {
                wanted.set(None);
            }
            if let Some(i) = moment.and_then(|x| nearest(&l.volts[part.clone()], x)) {
                let values = lines
                    .iter()
                    .map(|(name, points, colors)| (points[i], format!("{:.digits$} {unit} {name}", points[i][1]), colors[i]))
                    .collect::<Vec<_>>();
                let hour = l.volts[part.start + i][0];
                let when = format!("{}, {}\n{}", hours(hour), dates.moment(self.started + hour * 3600.0), word(l.flow[part.start + i]));
                probe(ui, &shown.transform, &values, &when);
            }
        };
        if wide {
            ui.columns(3, |c| plots.iter().zip(c).for_each(|(p, ui)| one(ui, p)));
        } else {
            plots.iter().for_each(|p| one(ui, p));
        }
        ui.horizontal(|ui| {
            ui.set_min_height(30.0);
            if view.is_some() && ui.button("Whole curve").clicked() {
                wanted.set(None);
            }
            let how = if view.is_some() {
                "or double click. Drag to move it. Shift + drag, or Ctrl + wheel, to look closer."
            } else {
                "Drag over a part of a curve to see it closely, or Ctrl + wheel."
            };
            ui.label(RichText::new(how).small().color(dim(ui)));
        });
        if wanted.get() != view {
            ui.data_mut(|d| match wanted.get() {
                Some(x) => drop(d.insert_temp(seen, x)),
                None => d.remove::<(f64, f64)>(seen),
            });
            ui.ctx().request_repaint();
        }
        if hovered.get() != moment {
            ui.data_mut(|d| match hovered.get() {
                Some(x) => drop(d.insert_temp(id, x)),
                None => d.remove::<f64>(id),
            });
            ui.ctx().request_repaint();
        }
    }
}

/// The parts of a line that have one color. Each begins at the last point of the one before, so there is no gap.
fn parts(colors: &[Color32]) -> Vec<(std::ops::Range<usize>, Color32)> {
    let mut all = Vec::new();
    let mut from = 0;
    for same in colors.chunk_by(|a, b| a == b) {
        all.push((from.max(1) - 1..from + same.len(), same[0]));
        from += same.len();
    }
    all
}

/// Where the first of the lowest and of the highest values is.
fn ends(values: impl Iterator<Item = f64>) -> Option<[usize; 2]> {
    let mut found: Option<[(usize, f64); 2]> = None;
    for (i, v) in values.enumerate() {
        let [low, high] = found.get_or_insert([(i, v); 2]);
        if v < low.1 {
            *low = (i, v);
        }
        if v > high.1 {
            *high = (i, v);
        }
    }
    found.map(|f| f.map(|x| x.0))
}

/// How far a plot has to reach so that there is room for the mark behind `to`, seen from the other end.
fn room(from: f64, to: f64, from_zero: bool) -> f64 {
    to + (to - if from_zero { 0.0 } else { from }) * 0.2
}

/// Which points to mark, with their texts; `true`: the highest. Nothing for zero, and only one when all are the same.
fn extremes(points: &[[f64; 2]], digits: usize) -> Vec<(usize, String, bool)> {
    let Some([low, high]) = ends(points.iter().map(|p| p[1])) else { return Vec::new() };
    let one = |i: usize, top| (i, format!("{:.digits$}", points[i][1]), top);
    let mut all = vec![one(high, true), one(low, false)];
    all.dedup_by(|a, b| a.1 == b.1);
    all.retain(|x| x.1.bytes().any(|c| (b'1'..=b'9').contains(&c)));
    all
}

/// Always to be seen: the highest and the lowest point of every line, with their values.
fn marks(ui: &Ui, t: &egui_plot::PlotTransform, lines: &[(&[[f64; 2]], &[Color32])], digits: usize) {
    let area = *t.frame();
    let p = ui.painter().with_clip_rect(area);
    let mut taken: Vec<Rect> = Vec::new();
    for (points, colors) in lines {
        for (i, text, top) in extremes(points, digits) {
            let (at, color) = (t.position_from_point(&points[i].into()), colors[i]);
            let text = p.layout_no_wrap(text, FontId::proportional(12.5), Color32::from_rgb(14, 15, 18));
            let size = text.size() + vec2(8.0, 2.0);
            // above the highest, below the lowest, or wherever it hides no other one
            let (x, y) = (size.x / 2.0 + 8.0, size.y / 2.0 + 7.0);
            let up = if top { -y } else { y };
            let place = |by: Vec2| {
                let r = Rect::from_center_size(at + by, size);
                r.translate(vec2((area.left() - r.left()).max(0.0) - (r.right() - area.right()).max(0.0), 0.0))
            };
            let places = [vec2(0.0, up), vec2(-x, 0.0), vec2(x, 0.0), vec2(0.0, -up)].map(place);
            let free = |r: &&Rect| area.contains_rect(**r) && !r.contains(at) && !taken.iter().any(|t| t.intersects(**r));
            let r = *places.iter().find(free).unwrap_or(&places[0]);
            taken.push(r);
            p.circle(at, 4.0, ui.visuals().faint_bg_color, Stroke::new(2.0, color));
            p.rect_filled(r, 3, color);
            p.galley(r.min + vec2(4.0, 1.0), text, Color32::BLACK);
        }
    }
}

fn hours(x: f64) -> String {
    let s = (x * 3600.0).round() as i64;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if s == 0 { format!("{h}:{m:02} h") } else { format!("{h}:{m:02}:{s:02}") }
}

/// The lines of the grid at round times. Its own ones are at tenths of an hour, which is odd when looking closely.
fn moments(grid: egui_plot::GridInput) -> Vec<egui_plot::GridMark> {
    const STEPS: [i64; 8] = [10, 60, 300, 900, 3600, 4 * 3600, 12 * 3600, 48 * 3600];
    let finest = STEPS.iter().position(|s| *s as f64 / 3600.0 >= grid.base_step_size).unwrap_or(STEPS.len() - 1);
    let step = STEPS[finest];
    let (from, to) = grid.bounds;
    let count = |hour: f64| (hour * 3600.0 / step as f64) as i64;
    (count(from) - 1..=count(to) + 1)
        .map(|n| n * step)
        .filter(|t| (from..=to).contains(&(*t as f64 / 3600.0)))
        .map(|t| {
            let size = STEPS[finest..].iter().take_while(|s| t % **s == 0).last().unwrap_or(&step);
            egui_plot::GridMark { value: t as f64 / 3600.0, step_size: *size as f64 / 3600.0 }
        })
        .collect()
}

/// The point next to `x`; none if there are none.
fn nearest(points: &[[f64; 2]], x: f64) -> Option<usize> {
    let i = points.partition_point(|p| p[0] < x);
    [i.checked_sub(1), Some(i)]
        .into_iter()
        .flatten()
        .filter(|&i| i < points.len())
        .min_by(|&a, &b| (points[a][0] - x).abs().total_cmp(&(points[b][0] - x).abs()))
}

/// A line at the moment under the mouse, a dot on every curve, and a box with the values. It stays inside the plot and
/// goes to the side with more room, away from the points.
fn probe(ui: &Ui, t: &egui_plot::PlotTransform, values: &[([f64; 2], String, Color32)], when: &str) {
    let area = *t.frame();
    let p = ui.painter().with_clip_rect(area);
    let at: Vec<Pos2> = values.iter().map(|(v, _, _)| t.position_from_point(&(*v).into())).collect();
    let Some(x) = at.first().map(|a| a.x) else { return };
    p.vline(x, area.y_range(), Stroke::new(1.0, dim(ui)));
    for (a, (_, _, color)) in at.iter().zip(values) {
        p.circle_filled(*a, 4.0, *color);
    }
    let mut job = egui::text::LayoutJob::default();
    for (_, text, color) in values {
        job.append(&format!("{}\n", text.trim()), 0.0, egui::TextFormat::simple(FontId::proportional(15.0), *color));
    }
    job.append(when, 0.0, egui::TextFormat::simple(FontId::proportional(13.0), ui.visuals().text_color()));
    let text = p.layout_job(job);
    let size = text.size() + vec2(18.0, 12.0);
    let left = if x > area.center().x { x - 12.0 - size.x } else { x + 12.0 };
    // above or below, away from the points
    let middle = at.iter().map(|a| a.y).sum::<f32>() / at.len() as f32;
    let top = if middle > area.center().y { area.top() + 6.0 } else { area.bottom() - size.y - 6.0 };
    let r = Rect::from_min_size(pos2(left.clamp(area.left(), (area.right() - size.x).max(area.left())), top), size);
    p.rect(r, 8, ui.visuals().window_fill, Stroke::new(1.0, dim(ui).gamma_multiply(0.6)), StrokeKind::Inside);
    p.galley(r.min + vec2(9.0, 6.0), text, ui.visuals().text_color());
}

fn plot<'a>(ui: &Ui, id: impl std::hash::Hash + std::fmt::Debug, from_zero: bool, x: impl Fn(f64) -> String + 'a) -> Plot<'a> {
    let p = Plot::new(ui.scope_id().with(id))
        .height(170.0)
        .allow_drag(false)
        .allow_zoom(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .allow_double_click_reset(false)
        .show_background(false)
        // the same room for the numbers in every plot, or the curves jump from one battery to the next
        .y_axis_min_width(46.0)
        .grid_color(ui.visuals().text_color().gamma_multiply(0.28))
        .grid_spacing(egui::Rangef::new(26.0, 200.0))
        // `probe` does this better
        .show_crosshair(false)
        .show_x(false)
        .show_y(false)
        .label_formatter(|_| None)
        .x_axis_formatter(move |m, _| x(m.value));
    if from_zero { p.include_y(0.0) } else { p }
}

/// The measured capacities of a battery over its life.
pub fn life(ui: &mut Ui, id: &str, measured: &[(f64, f64)], rated: f64, dates: Dates) {
    let points: Vec<[f64; 2]> = measured.iter().map(|&(t, c)| [t / 86400.0, c]).collect();
    let day = move |x: f64| dates.day(x * 86400.0);
    let grid = ui.visuals().text_color().gamma_multiply(0.35);
    let all = points.clone();
    let high = all.iter().map(|p| p[1]).fold(0.0, f64::max);
    let shown = plot(ui, ("life", id), true, day).include_y(rated * 1.08).include_y(room(0.0, high, true)).show(ui, |p| {
        p.hline(egui_plot::HLine::new("on the label", rated).color(grid).style(egui_plot::LineStyle::dashed_dense()));
        p.line(Line::new("", PlotPoints::from(points.clone())).color(GREEN).width(2.0));
        p.points(Points::new("", PlotPoints::from(points)).color(GREEN).radius(4.0));
    });
    marks(ui, &shown.transform, &[(&all, &vec![GREEN; all.len()])], 0);
    if let Some(i) = shown.response.hover_pos().and_then(|at| nearest(&all, shown.transform.value_from_position(at).x)) {
        let text = format!("{:.0} mAh, {:.0} %", all[i][1], (all[i][1] / rated * 100.0).floor());
        probe(ui, &shown.transform, &[(all[i], text, GREEN)], &day(all[i][0]));
    }
}

/// A QR code, always black on white.
pub fn qr(ui: &mut Ui, text: &str, size: f32) {
    let Ok(code) = qrcode::QrCode::new(text) else { return };
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 6, Color32::WHITE);
    let n = code.width();
    // whole pixels, so that no lines show between the dots
    let scale = ui.ctx().pixels_per_point();
    let dot = (size * scale / (n + 8) as f32).floor() / scale;
    let start: Pos2 = ((r.center() - Vec2::splat(dot * n as f32 / 2.0)).to_vec2() * scale).round().to_pos2() / scale;
    for (i, _) in code.to_colors().iter().enumerate().filter(|(_, c)| **c == qrcode::Color::Dark) {
        p.rect_filled(Rect::from_min_size(start + vec2((i % n) as f32, (i / n) as f32) * dot, Vec2::splat(dot)), 0, Color32::BLACK);
    }
}

#[cfg(test)]
pub mod tests {
    use super::{BLUE, Curves, Dates, GREEN, ORANGE, calm, extremes, flow, ink, nearest, parts};
    use battery_core::store::{Sample, Session};
    use chrono::TimeZone;

    #[test]
    fn dates() {
        let t = chrono::Local.with_ymd_and_hms(2024, 2, 5, 14, 5, 9).unwrap().timestamp() as f64;
        assert_eq!(
            Dates::ALL.map(|d| d.when(t)),
            ["5 Feb 2024", "2024-02-05 14:05:09", "2024-02-05 14:05", "05.02.2024 14:05", "05/02/2024 14:05", "02/05/2024 2:05 PM"]
        );
        assert!(Dates::ALL.iter().all(|d| Dates::named(d.name()) == *d));
        assert_eq!((Dates::named(""), Dates::Iso.day(t)), (Dates::Words, "2024-02-05".into()));
    }

    #[test]
    fn highest_and_lowest() {
        let texts = |all: &[f64], digits| {
            let points: Vec<[f64; 2]> = all.iter().enumerate().map(|(i, v)| [i as f64, *v]).collect();
            extremes(&points, digits)
        };
        // the first one, when there are several
        assert_eq!(texts(&[1.2, 1.45, 1.45, 1.1, 1.1], 2), [(1, "1.45".into(), true), (3, "1.10".into(), false)]);
        // a zero says nothing, and the same number isn't said twice
        assert_eq!(texts(&[0.0, 700.0, 0.2], 0), [(1, "700".into(), true)]);
        assert_eq!(texts(&[0.241, 0.243], 2), [(1, "0.24".into(), true)]);
        assert!(texts(&[0.0, 0.0], 0).is_empty() && texts(&[], 0).is_empty());
    }

    #[test]
    fn a_line_with_two_colors_has_no_gap() {
        assert_eq!(parts(&[BLUE, BLUE, ORANGE, ORANGE, BLUE]), [(0..2, BLUE), (1..4, ORANGE), (3..5, BLUE)]);
        assert_eq!(parts(&[ORANGE]), [(0..1, ORANGE)]);
    }

    #[test]
    fn green_is_only_what_is_full() {
        let at = |mode: &str| Sample { t: 0.0, v: 1.4, a: 0.0, charged: 0.0, discharged: 0.0, mode: mode.into(), temperature: None };
        let colors = |program: &str| {
            let s = battery_core::store::Session { program: Some(program.into()), ..session() };
            ["Charging", "Discharging", "Ready", "Error"].map(|m| ink(flow(&s, &at(m))))
        };
        assert_eq!(colors("Cycle"), [BLUE, ORANGE, GREEN, BLUE]);
        // finished, but empty
        assert_eq!(colors("Discharge"), [BLUE, ORANGE, ORANGE, BLUE]);
        assert!(parts(&[]).is_empty());
    }

    pub fn session() -> Session {
        Session {
            id: "x".into(),
            device: String::new(),
            slot: "1".into(),
            battery: None,
            started: 0.0,
            seen: 0.0,
            ended: None,
            chemistry: "NiMH".into(),
            program: None,
            mode: "Charging".into(),
            minutes: 0,
            charged: 0.0,
            discharged: 0.0,
            capacity: None,
            error: false,
            empty: false,
        }
    }

    #[test]
    fn a_long_curve_keeps_its_peaks() {
        let sample = |i: usize| {
            let v = [1.3, 1.9, 0.8][usize::from(i == 4321) + 2 * usize::from(i == 7777)];
            Sample { t: i as f64 * 10.0, v, a: 0.5, charged: i as f64, discharged: 0.0, mode: "Charging".into(), temperature: None }
        };
        let all: Vec<Sample> = (0..9000).map(sample).collect();
        let s = session();
        // a zigzag becomes its middle, a single peak and the change of direction stay
        let some = |amps: &[f64]| -> Vec<Sample> {
            let mode = |i| if i < 8 { "Charging" } else { "Discharging" }.to_string();
            amps.iter().enumerate().map(|(i, a)| Sample { t: i as f64 * 6.0, a: *a, mode: mode(i), ..sample(i) }).collect()
        };
        let amps = |all: &[f64]| calm(&some(all)).iter().map(|x| (x.a * 100.0).round() as i64).collect::<Vec<_>>();
        assert_eq!(amps(&[1.0, 0.8, 1.0, 0.8, 1.0, 1.0, 1.0, 1.0, 0.0, 0.3]), [100, 90, 90, 90, 100, 100, 100, 100, 0, 30]);
        assert_eq!(amps(&[1.0, 1.0, 0.5, 1.0, 1.0]), [100, 100, 50, 100, 100]);
        // an empty battery: the start isn't in the curve of the voltage; one that stays low is
        let volts = |v: &[f64]| {
            let all: Vec<Sample> = some(&vec![1.0; v.len()]).into_iter().zip(v).map(|(x, v)| Sample { v: *v, ..x }).collect();
            Curves::new(&s, &all).whole.skip
        };
        assert_eq!([volts(&[1.2, 0.4, 0.4, 1.3, 1.4]), volts(&[1.2, 1.3]), volts(&[0.4, 0.5])], [3, 0, 0]);
        let c = Curves::new(&s, &all);
        assert!(c.whole.volts.len() < 1600);
        assert_eq!(extremes(&c.whole.volts, 1).into_iter().map(|x| x.1).collect::<Vec<_>>(), ["1.9", "0.8"]);
    }

    #[test]
    fn curves_for_the_phone() {
        // a day and a half, with a zigzag at the start
        let sample = |i: usize| Sample {
            t: 5000.0 + i as f64 * 6.0,
            v: if i < 5 {
                0.004
            } else if i == 7777 {
                1.5432
            } else {
                1.3
            },
            a: if i < 40 && i.is_multiple_of(2) { 0.8 } else { 1.0 },
            charged: i as f64,
            discharged: 2222.4,
            mode: if i < 9000 { "Charging" } else { "Discharging" }.into(),
            temperature: None,
        };
        let all: Vec<Sample> = (0..20000).map(sample).collect();
        let s = Session { started: 5000.0, ..session() };
        let numbers =
            |v: &serde_json::Value, name: &str| v[name].as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect::<Vec<_>>();
        let v = super::for_phone(&s, &all, None, 130_000.0);
        assert!(v.to_string().len() < 8000, "{}", v.to_string().len());
        let points = numbers(&v, "at").len();
        assert!((200..260).contains(&points));
        for name in ["v", "a", "in", "out"] {
            assert_eq!(numbers(&v, name).len(), points, "{name}");
        }
        assert_eq!((v["flow"].as_str().unwrap().len(), v["flow"].as_str().unwrap().matches("io").count()), (points, 1));
        assert_eq!((numbers(&v, "v").into_iter().max(), v["end"].as_i64(), v["ago"].as_i64()), (Some(1543), Some(119_994), Some(125_000)));
        assert!(v["skip"].as_u64().unwrap() > 0 && numbers(&v, "a").into_iter().skip(1).all(|a| a >= 900));
        // five minutes: every point, as it was, and one more behind
        let v = super::for_phone(&s, &all, Some((0.0, 300.0)), 130_000.0);
        assert_eq!((numbers(&v, "at").len(), &numbers(&v, "a")[..4], v["skip"].as_u64()), (52, &[800, 1000, 800, 1000][..], Some(0)));
        // nonsense and nothing
        assert!(super::for_phone(&s, &all, Some((9e9, -1.0)), 0.0)["at"].as_array().unwrap().len() < 3);
        assert_eq!(super::for_phone(&s, &[], None, 0.0), serde_json::json!({}));
    }

    #[test]
    fn times_on_the_grid() {
        assert_eq!([0.0, 1.5, 0.0125].map(super::hours), ["0:00 h", "1:30 h", "0:00:45"]);
        // 15 minutes in view: every minute, stronger every five
        let all = super::moments(egui_plot::GridInput { bounds: (1.0, 1.25), base_step_size: 0.012 });
        assert_eq!(all.len(), 16);
        let size = |i: usize| (all[i].step_size * 3600.0).round();
        assert_eq!([0, 1, 5, 15].map(size), [3600.0, 60.0, 300.0, 900.0]);
        let long = super::moments(egui_plot::GridInput { bounds: (0.0, 5000.0), base_step_size: 300.0 });
        assert!(long.len() < 200);
    }

    #[test]
    fn nearest_point() {
        let p = [[0.0, 1.0], [1.0, 1.0], [3.0, 1.0]];
        assert_eq!([-5.0, 0.4, 0.6, 1.9, 2.1, 99.0].map(|x| nearest(&p, x)), [0, 0, 1, 1, 2, 2].map(Some));
        assert_eq!(nearest(&[], 1.0), None);
    }
}
