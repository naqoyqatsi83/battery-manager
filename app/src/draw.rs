//! Colors, batteries and curves.
use battery_core::store::{Sample, Session};
use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use egui_plot::{HoverPosition, Line, Plot, PlotPoints, Points};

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

pub fn when(t: f64) -> String {
    let Some(d) = chrono::DateTime::from_timestamp(t as i64, 0) else { return "?".into() };
    let d = d.with_timezone(&chrono::Local);
    let days = (chrono::Local::now().date_naive() - d.date_naive()).num_days();
    match days {
        0 => d.format("today, %H:%M").to_string(),
        1 => d.format("yesterday, %H:%M").to_string(),
        2..=300 => d.format("%-d %b, %H:%M").to_string(),
        _ => d.format("%-d %b %Y").to_string(),
    }
}

/// A time in the next days.
pub fn clock(t: f64) -> String {
    let Some(d) = chrono::DateTime::from_timestamp(t as i64, 0) else { return "?".into() };
    let d = d.with_timezone(&chrono::Local);
    d.format(if d.date_naive() == chrono::Local::now().date_naive() { "%H:%M" } else { "%a %H:%M" }).to_string()
}

pub fn duration(minutes: i64) -> String {
    if minutes < 60 { format!("{minutes} min") } else { format!("{}:{:02} h", minutes / 60, minutes % 60) }
}

/// Title, unit, digits, and the lines with name and color.
type One<'a> = (&'a str, &'a str, usize, Vec<(&'a str, &'a Vec<[f64; 2]>, Color32)>);

/// The curves of one charge.
pub struct Curves {
    pub session: String,
    pub seen: f64,
    volts: Vec<[f64; 2]>,
    amps: Vec<[f64; 2]>,
    charged: Vec<[f64; 2]>,
    discharged: Vec<[f64; 2]>,
}

impl Curves {
    pub fn new(s: &Session, all: &[Sample]) -> Curves {
        let step = (all.len() / 1500).max(1);
        let some: Vec<&Sample> = all.iter().enumerate().filter(|(i, _)| i % step == 0 || i + 1 == all.len()).map(|(_, x)| x).collect();
        let line = |f: fn(&Sample) -> f64| some.iter().map(|x| [(x.t - s.started) / 3600.0, f(x)]).collect::<Vec<_>>();
        Curves {
            session: s.id.clone(),
            seen: s.seen,
            volts: line(|x| x.v),
            amps: line(|x| x.a),
            charged: line(|x| x.charged),
            discharged: line(|x| x.discharged),
        }
    }

    pub fn show(&self, ui: &mut Ui) {
        if self.volts.len() < 2 {
            ui.label(RichText::new("The curves start in a few seconds.").color(dim(ui)));
            return;
        }
        let wide = ui.available_width() > 760.0;
        let plots: [One; 3] = [
            ("Voltage", "V", 3, vec![("", &self.volts, BLUE)]),
            ("Current", "A", 2, vec![("", &self.amps, BLUE)]),
            ("Capacity", "mAh", 0, vec![("in", &self.charged, BLUE), ("out", &self.discharged, ORANGE)]),
        ];
        let one = |ui: &mut Ui, (title, unit, digits, lines): &One| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{title}, {unit}")).strong());
                for (name, _, color) in lines.iter().filter(|l| !l.0.is_empty()) {
                    ui.label(RichText::new(*name).color(*color));
                }
            });
            plot(ui, (title, &self.session), unit, *digits, *unit != "V", hours).show(ui, |p| {
                for (name, points, color) in lines {
                    p.line(Line::new(*name, PlotPoints::from((*points).clone())).color(*color).width(2.0));
                }
            });
        };
        if wide {
            ui.columns(3, |c| plots.iter().zip(c).for_each(|(p, ui)| one(ui, p)));
        } else {
            plots.iter().for_each(|p| one(ui, p));
        }
    }
}

fn hours(x: f64) -> String {
    let m = (x * 60.0).round() as i64;
    format!("{}:{:02} h", m / 60, m % 60)
}

fn plot<'a>(
    ui: &Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    unit: &'a str,
    digits: usize,
    from_zero: bool,
    x: impl Fn(f64) -> String + Clone + 'a,
) -> Plot<'a> {
    let label = x.clone();
    let p = Plot::new(ui.scope_id().with(id))
        .height(170.0)
        .allow_drag(false)
        .allow_zoom(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .show_background(false)
        // the same room for the numbers in every plot, or the curves jump from one battery to the next
        .y_axis_min_width(46.0)
        .grid_color(ui.visuals().text_color().gamma_multiply(0.28))
        .grid_spacing(egui::Rangef::new(26.0, 200.0))
        .show_x(true)
        .show_y(false)
        .x_axis_formatter(move |m, _| x(m.value))
        .label_formatter(move |at| match at {
            HoverPosition::NearDataPoint { plot_name, position, .. } => {
                Some(format!("{} {:.digits$} {unit}\n{}", plot_name, position.y, label(position.x)).trim_start().to_string())
            }
            _ => None,
        });
    if from_zero { p.include_y(0.0) } else { p }
}

/// The measured capacities of a battery over its life.
pub fn life(ui: &mut Ui, id: &str, measured: &[(f64, f64)], rated: f64) {
    let points: Vec<[f64; 2]> = measured.iter().map(|&(t, c)| [t / 86400.0, c]).collect();
    let day =
        |x: f64| chrono::DateTime::from_timestamp((x * 86400.0) as i64, 0).map(|d| d.format("%-d %b %Y").to_string()).unwrap_or_default();
    let grid = ui.visuals().text_color().gamma_multiply(0.35);
    plot(ui, ("life", id), "mAh", 0, true, day).include_y(rated * 1.08).show(ui, |p| {
        p.hline(egui_plot::HLine::new("on the label", rated).color(grid).style(egui_plot::LineStyle::dashed_dense()));
        p.line(Line::new("", PlotPoints::from(points.clone())).color(GREEN).width(2.0));
        p.points(Points::new("", PlotPoints::from(points)).color(GREEN).radius(4.0));
    });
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
