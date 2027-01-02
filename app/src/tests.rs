//! Clicks through the window with the pretend charger, without a screen. With SHOTS=<folder> it also saves pictures.
use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Several windows at once crash where there is no screen: on Windows in its own renderer (WARP), on Linux now and then in
/// libvulkan.
static ONE_BY_ONE: Mutex<()> = Mutex::new(());

struct Window {
    h: Harness<'static, Option<App>>,
    name: &'static str,
    /// The last field: the next one starts when the window is gone.
    _turn: MutexGuard<'static, ()>,
}

impl Window {
    fn demo(name: &'static str, size: [f32; 2], theme: egui::Theme) -> Window {
        let show = |ui: &mut egui::Ui, app: &mut Option<App>| {
            app.get_or_insert_with(|| {
                draw::style(ui.ctx());
                App::new(work::start(None, ui.ctx().clone()).expect("the demo"))
            })
            .ui(ui);
        };
        let turn = ONE_BY_ONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut w = Window { h: Harness::builder().with_size(size).with_theme(theme).wgpu().build_ui_state(show, None), name, _turn: turn };
        // the demo runs through its first hour
        let start = Instant::now();
        while !w.app().shared.live().at.is_some_and(|t| work::now() - t < 3.0) {
            assert!(start.elapsed() < Duration::from_secs(20), "the pretend charger doesn't start");
            std::thread::sleep(Duration::from_millis(50));
        }
        w.steps();
        w
    }
    fn app(&mut self) -> &mut App {
        self.h.state_mut().as_mut().expect("started")
    }
    fn steps(&mut self) {
        self.h.run_steps(5);
    }
    fn click(&mut self, label: &str) {
        self.h.get_by_label(label).click();
        self.steps();
    }
    /// The "Remove" of the question; the one that has opened it is still there behind it.
    fn confirm(&mut self) {
        self.h.query_all_by_label("Remove").last().expect("the question").click();
        self.steps();
    }
    fn sees(&self, text: &str) -> bool {
        self.h.query_all_by_label_contains(text).next().is_some()
    }
    fn shot(&mut self, page: &str) {
        let picture = self.h.render().expect("a picture");
        if let Ok(dir) = std::env::var("SHOTS") {
            picture.save(format!("{dir}/{}-{page}.png", self.name)).expect("saved");
        }
    }
    /// Where the slots and the display are.
    fn places(&self) -> Vec<egui::Rect> {
        ["Slot 1", "Slot 2", "Slot 3", "Slot 4", "Slot A", "Progress", "Slot B"].iter().map(|l| self.h.get_by_label(l).rect()).collect()
    }
    fn press(&mut self, button: egui::PointerButton) {
        for pressed in [true, false] {
            let pos = egui::pos2(500.0, 300.0);
            self.h.event(egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() });
        }
        self.steps();
    }
    /// The first of the texts in the list, from the top.
    fn first(&self, texts: &[&str]) -> String {
        let top = |t: &&&str| self.h.query_all_by_label(t).map(|n| n.rect().top()).fold(f32::MAX, f32::min);
        texts.iter().min_by(|a, b| top(a).total_cmp(&top(b))).expect("some").to_string()
    }
    fn number_in(&mut self, slot: &str) -> Option<i64> {
        let id = self.app().shared.store().open_sessions().get(slot)?.battery.clone();
        self.app().data.battery(id.as_deref()).map(|b| b.no)
    }
}

fn walk(name: &'static str, size: [f32; 2], theme: egui::Theme) {
    let mut w = Window::demo(name, size, theme);
    assert_eq!(["1", "2", "3", "4", "A"].map(|s| w.number_in(s)), [Some(3), Some(1), Some(6), None, Some(12)]);
    assert!(w.sees("recording, NiMH") && w.sees("Progress") && w.sees("empty about"));
    w.shot("charger");
    // the picture of the battery opens its curves
    let at = w.h.get_by_label("Slot 2").rect().left_center() - egui::vec2(30.0, -60.0);
    for pressed in [true, false] {
        w.h.event(egui::Event::PointerMoved(at));
        w.h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
    }
    let before = w.places();
    w.steps();
    assert!(w.sees("Voltage, V") && w.sees("Cycle since"));
    assert_eq!(w.places(), before, "something moved when a battery was chosen");
    w.shot("curves");
    let at = w.h.get_by_label("Voltage, V").rect().left_bottom() + egui::vec2(190.0, 80.0);
    w.h.hover_at(at);
    w.steps();
    w.shot("hover");
    w.click("All about it");
    assert!(w.sees("Capacity over its life") && w.sees("brand new") && w.sees("discharged with 0.2") && w.sees("ADJ-DIS 450 mA"));
    w.shot("battery");
    let at = w.h.get_by_label("Capacity over its life, mAh").rect().left_bottom() + egui::vec2(250.0, 80.0);
    w.h.hover_at(at);
    w.steps();
    w.shot("hover-life");
    w.click("Edit");
    w.shot("edit");
    w.click("Cancel");
    w.click("Batteries");
    assert!(w.sees("torch") && w.sees("not measured yet"));
    w.shot("batteries");
    w.click("History");
    w.shot("history");
    // the newest of the finished ones: removed, undone, removed, found again
    let n = w.app().data.sessions.len();
    let old = w.app().data.sessions.iter().find(|s| s.ended.is_some()).expect("in the demo").id.clone();
    w.app().chosen = vec![old.clone()];
    w.steps();
    w.click("Remove");
    // it asks first, and says what would be lost
    assert!(w.sees("Remove this charge?") && w.sees("loses this result"));
    w.shot("remove");
    w.click("Cancel");
    assert_eq!(w.app().data.sessions.len(), n);
    w.click("Remove");
    w.confirm();
    assert!(w.app().data.sessions.len() == n - 1 && w.sees("was removed"));
    w.shot("removed");
    w.click("Undo");
    assert!(w.app().data.sessions.len() == n && !w.sees("was removed"));
    w.app().chosen = vec![old.clone()];
    w.steps();
    w.click("Remove");
    w.confirm();
    w.click("Removed (1)");
    w.app().chosen = vec![old];
    w.steps();
    w.click("Put back");
    assert!(w.app().data.sessions.len() == n && !w.sees("Removed ("));
    w.click("Settings");
    w.click("Pair another phone");
    assert!(w.app().shared.live().phone.offer.is_some());
    w.shot("settings");
    w.click("Cancel");
    assert!(w.app().shared.live().phone.offer.is_none());
}

#[test]
fn every_page() {
    walk("dark", [1100.0, 800.0], egui::Theme::Dark);
}

#[test]
fn every_page_in_a_small_light_window() {
    walk("light", [800.0, 700.0], egui::Theme::Light);
}

#[test]
fn choosing_adding_and_mistakes() {
    let mut w = Window::demo("forms", [1000.0, 800.0], egui::Theme::Dark);
    let session = w.app().shared.store().open_sessions()["1"].id.clone();
    // another battery for slot 1: the one that was in slot 2 moves
    w.app().form = forms::Form::Pick { session, slot: "1".into(), find: "1".into() };
    w.steps();
    w.shot("pick");
    w.h.key_press(egui::Key::Enter);
    w.steps();
    assert_eq!((w.number_in("1"), w.number_in("2")), (Some(1), None));
    assert!(w.sees("Which battery?") && !w.sees("fast charging") && w.sees("discharging, then") && !w.sees("almost"));
    // 800 mAh and 1.03 A
    let small = w.app().data.batteries.iter().find(|b| b.no == 8).expect("in the demo").id.clone();
    let session = w.app().shared.store().open_sessions()["1"].id.clone();
    w.app().act(|s| s.assign(&session, Some(&small)));
    w.steps();
    assert!(w.sees("8: fast charging") && w.sees("ADJ-CHA 500 mA"));
    w.shot("fast");
    w.click("Which battery?");
    w.click("+ New battery");
    assert!(w.sees("New battery in slot 2"));
    w.click("brand new");
    w.shot("new");
    w.click("Add");
    assert_eq!(w.number_in("2"), Some(13));
    assert!(w.app().data.batteries.iter().any(|b| b.no == 13 && b.fresh));

    // no phone: said on every page, until somebody doesn't want one
    assert!(w.sees("phone paired") && !w.sees("only half of it"));
    w.app().shared.live().phone.paired = false;
    w.steps();
    assert!(w.sees("no phone") && w.sees("only half of it"));
    w.shot("no-phone");
    w.click("I do it by hand");
    assert!(w.sees("no phone") && !w.sees("only half of it"));

    // a number that is taken: the form stays and says why
    w.click("Batteries");
    w.click("+ Add batteries");
    let forms::Form::Add(_) = &w.app().form else { panic!("no form") };
    w.click("Cancel");
    let mut b = w.app().data.batteries[0].clone();
    b.no = 2;
    w.app().form = forms::Form::Edit(Box::new(b));
    w.steps();
    w.click("Save");
    assert!(w.sees("this number is taken"));
    w.shot("taken");
    w.click("Cancel");
    assert!(!w.sees("this number is taken"));

    w.click("Stickers");
    assert!(w.sees("to 37") && !w.sees("Already in use"));
    w.shot("stickers");
    w.click("Cancel");

    w.click("Types");
    w.click("+ New type");
    w.click("Save");
    assert!(w.sees("are needed"));
    w.shot("type");
    w.click("Cancel");
    w.click("Close");
}

/// Many types: the list uses the height of the window, and its buttons are never outside.
#[test]
fn looking_closely() {
    let mut w = Window::demo("close", [1100.0, 900.0], egui::Theme::Dark);
    let id = w.app().shared.store().open_sessions()["1"].id.clone();
    let seen = egui::Id::unique(("view", &id));
    w.app().chosen = vec![id];
    w.steps();
    assert!(w.sees("Drag over a part") && !w.sees("Whole curve"));
    let from = w.h.get_by_label("Voltage, V").rect().left_bottom() + egui::vec2(120.0, 90.0);
    let drag = |w: &mut Window, by: f32| {
        let button =
            |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        w.h.event(egui::Event::PointerMoved(from));
        w.h.run_steps(1);
        w.h.event(button(from, true));
        w.h.run_steps(1);
        for part in 1..=4 {
            w.h.event(egui::Event::PointerMoved(from + egui::vec2(by * part as f32 / 4.0, 0.0)));
            w.h.run_steps(1);
        }
        if by > 40.0 {
            w.shot("drag");
        }
        w.h.event(button(from + egui::vec2(by, 0.0), false));
        w.steps();
    };
    drag(&mut w, 60.0);
    assert!(w.sees("Whole curve"));
    w.shot("near");
    // now a drag moves it, and stops at the end of the curve
    let view = |w: &Window| w.h.ctx.data(|d| d.get_temp::<(f64, f64)>(seen)).unwrap();
    let before = view(&w);
    drag(&mut w, -60.0);
    let after = view(&w);
    assert!(after.0 > before.0 && ((after.1 - after.0) - (before.1 - before.0)).abs() < 1e-6, "{before:?} {after:?}");
    drag(&mut w, 60.0);
    assert!((view(&w).0 - before.0).abs() < (before.1 - before.0) * 0.05, "{before:?} {:?}", view(&w));
    for _ in 0..12 {
        drag(&mut w, 300.0);
    }
    let start = view(&w);
    assert!(start.0 >= 0.0 && start.0 < before.0 && ((start.1 - start.0) - (before.1 - before.0)).abs() < 1e-6, "{start:?}");
    w.shot("moved");
    w.click("Whole curve");
    assert!(!w.sees("Whole curve"));
    // a click is not a zoom
    drag(&mut w, 0.0);
    assert!(!w.sees("Whole curve"));
}

#[test]
fn long_lists_fit() {
    for (name, size) in [("long", [1100.0, 780.0]), ("long-small", [800.0, 520.0])] {
        let mut w = Window::demo(name, size, egui::Theme::Dark);
        let one = w.app().data.models[0].clone();
        for i in 0..30 {
            w.app().data.models.push(Model { id: format!("m{i}"), name: format!("Number {i}"), ..one.clone() });
        }
        for (form, last) in [(forms::Form::Types, "Close"), (pick(), "Cancel")] {
            w.app().form = form;
            w.steps();
            w.shot(if last == "Close" { "types" } else { "pick" });
            let button = w.h.get_by_label(last).rect();
            w.steps();
            assert_eq!(w.h.get_by_label(last).rect(), button, "{name}: {last} moves");
            assert!(button.bottom() < size[1] - 20.0, "{name}: {last} at {button:?}");
        }
    }
}

fn pick() -> forms::Form {
    forms::Form::Pick { session: "none".into(), slot: "1".into(), find: String::new() }
}

#[test]
fn back_and_forward() {
    use egui::PointerButton::{Extra1, Extra2};
    let mut w = Window::demo("steps", [1100.0, 780.0], egui::Theme::Dark);
    let now = |w: &mut Window| (w.app().page as u8, w.app().battery.clone(), w.app().chosen.clone());
    w.press(Extra1);
    assert_eq!(now(&mut w), (Page::Charger as u8, None, vec![]));
    w.click("Batteries");
    // never used, so that it can be deleted
    let id = w.app().data.batteries.iter().find(|b| b.no == 4).expect("in the demo").id.clone();
    w.app().battery = Some(id.clone());
    w.steps();
    w.click("History");
    let charge = w.app().data.sessions.iter().find(|s| s.ended.is_some()).expect("in the demo").id.clone();
    w.app().chosen = vec![charge.clone()];
    w.steps();
    let all = [
        (Page::Charger as u8, None, vec![]),
        (Page::Batteries as u8, None, vec![]),
        (Page::Batteries as u8, Some(id.clone()), vec![]),
        (Page::History as u8, None, vec![]),
        (Page::History as u8, None, vec![charge]),
    ];
    for place in all.iter().rev().skip(1) {
        w.press(Extra1);
        assert_eq!(&now(&mut w), place);
    }
    for place in &all[1..] {
        w.press(Extra2);
        assert_eq!(&now(&mut w), place);
    }
    w.press(Extra2);
    assert_eq!(now(&mut w), all[4]);
    w.h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::ArrowLeft);
    w.steps();
    assert_eq!(now(&mut w), all[3]);
    // nothing that was typed is lost
    w.app().form = forms::Form::Types;
    w.steps();
    w.press(Extra1);
    assert_eq!(now(&mut w), all[3]);
    w.app().form = forms::Form::None;
    // a deleted battery is skipped, and a new page forgets the way forward
    assert!(w.app().act(|s| s.delete_battery(&id)).is_some());
    w.steps();
    w.press(Extra1);
    assert_eq!(now(&mut w), all[1]);
    w.click("Settings");
    w.press(Extra2);
    assert_eq!(now(&mut w).0, Page::Settings as u8);
}

#[test]
fn sorted_lists_and_dates() {
    let mut w = Window::demo("lists", [1100.0, 820.0], egui::Theme::Dark);
    w.click("Batteries");
    assert!(w.sees("bought second-hand"));
    assert_eq!(w.first(&["1", "9", "10", "12"]), "1");
    w.click("No.");
    assert_eq!(w.first(&["1", "9", "10", "12"]), "1");
    w.click("No.");
    assert_eq!(w.first(&["1", "9", "10", "12"]), "12");
    w.shot("sorted");
    w.click("No.");
    assert!(w.app().order.is_empty() && w.first(&["1", "9", "10", "12"]) == "1");
    // the row that is clicked is the one that opens
    w.click("12");
    let id = w.app().battery.clone();
    assert_eq!(w.app().data.battery(id.as_deref()).map(|b| b.no), Some(12));
    w.click("Batteries");
    // without a value: at the end, both ways
    for _ in 0..2 {
        w.click("Health");
        assert_ne!(w.first(&["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12"]), "12");
        assert!(["1", "2", "5", "6"].contains(&&*w.first(&["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12"])));
    }
    w.click("Settings");
    w.shot("dates");
    for d in draw::Dates::ALL {
        w.app().act(|s| s.set("dates", d.name()));
        w.steps();
        assert_eq!(w.app().data.dates, d);
        w.click("Batteries");
        w.shot(&format!("batteries-{}", d.name()));
        w.click("History");
        w.shot(&format!("history-{}", d.name()));
    }
    let times = |w: &Window| w.h.query_all_by_label_contains(" mAh").count();
    assert!(times(&w) > 0);
    w.click("Capacity");
    w.click("Capacity");
    w.shot("history-sorted");
}

#[test]
fn a_battery_that_should_be_full() {
    let mut w = Window::demo("full", [1100.0, 780.0], egui::Theme::Dark);
    assert!(!w.sees("should be full"));
    // the one in slot 1 was measured, and holds much less than what has gone in
    let id = w.app().shared.store().open_sessions()["1"].battery.clone().expect("known");
    w.app().data.capacities.insert(id, 500.0);
    let before = w.places();
    w.steps();
    assert!(w.sees("should be full. Is it hot?") && w.sees("but it holds only 500. If it is hot, take it out!"));
    assert_eq!(w.places(), before, "something moved");
    w.shot("hint");
}

#[test]
fn measured_long_ago() {
    let day = 86400.0;
    for (name, size) in [("due", [1100.0, 780.0]), ("due-small", [800.0, 600.0])] {
        let mut w = Window::demo(name, size, egui::Theme::Dark);
        assert!(!w.sees("CYCLE is due"));
        let before = w.places();
        let id = |w: &mut Window, no: i64| w.app().data.batteries.iter().find(|b| b.no == no).expect("in the demo").id.clone();
        // 1 is measured just now, 6 is only charged
        for no in [1, 6] {
            let id = id(&mut w, no);
            w.app().data.due.set(&id, work::now() - 400.5 * day);
        }
        w.steps();
        assert_eq!(w.h.query_all_by_label("CYCLE is due").count(), 1);
        assert_eq!(w.places(), before, "something moved");
        w.shot("charger");
        // both kinds have a number, and it opens the list
        w.click("Fleet");
        assert!(w.sees("8 new, 2 again"));
        w.shot("fleet");
        w.click("Show: To measure");
        assert!(w.sees("10 of 12") && w.sees("35 days ago"));
        w.shot("list");
        w.click("Show all");
        assert!(w.sees("in 310 days") || w.sees("in 311 days"));
        // the next one first, and those without a date at the end
        w.click("Next CYCLE");
        assert_eq!(w.first(&["1", "2", "3", "5", "6", "12"]), "1");
        w.click("Next CYCLE");
        assert!(["2", "5"].contains(&&*w.first(&["1", "2", "3", "5", "6", "12"])));
        w.app().battery = Some(id(&mut w, 6));
        w.steps();
        assert!(w.sees("due, 35 days ago"));
        w.shot("battery");
        // never: nothing is said any more
        w.click("Settings");
        w.shot("settings");
        assert!(w.sees("Measure again"));
        w.app().act(|s| s.set("again", "never"));
        // the page does that, too
        w.app().order.clear();
        w.click("Batteries");
        assert!(!w.sees("Next CYCLE"));
        w.shot("never");
        w.click("Charges");
        w.click("Charges");
        assert_eq!(w.app().order.get("batteries"), Some(&(5, true)));
        assert!(["1", "2", "5", "6"].contains(&&*w.first(&["1", "2", "3", "5", "6", "12"])));
    }
}

#[test]
fn several_batteries_together() {
    let mut w = Window::demo("several", [1100.0, 780.0], egui::Theme::Dark);
    w.click("Batteries");
    let ticked = |w: &mut Window| -> Vec<i64> {
        let a = w.app();
        let mut all: Vec<i64> = a.ticked.iter().filter_map(|id| Some(a.data.battery(Some(id))?.no)).collect();
        all.sort();
        all
    };
    let top = w.h.get_by_label("Choose 5").rect().top();
    w.click("Choose 5");
    // a tick opens nothing, and nothing moves
    assert!(w.app().battery.is_none() && w.sees("1 chosen"));
    assert_eq!(w.h.get_by_label("Choose 5").rect().top(), top);
    w.click("Choose 5");
    assert_eq!(ticked(&mut w), Vec::<i64>::new());
    w.click("Choose 2");
    let shift = egui::Modifiers::SHIFT;
    w.h.get_by_label("Choose 4").click_modifiers(shift);
    w.steps();
    assert_eq!(ticked(&mut w), [2, 3, 4]);
    // Ctrl on the row does the same as the box
    w.h.get_by_label("3").click_modifiers(egui::Modifiers::COMMAND);
    w.steps();
    assert_eq!(ticked(&mut w), [2, 4]);
    w.shot("ticked");
    let notes: Vec<_> = w.app().data.batteries.iter().map(|b| (b.no, b.note.clone(), b.model.id.clone())).collect();
    w.click("Used in ...");
    assert!(w.sees("Used in, for 2 batteries") && w.sees("Or one of these"));
    w.shot("used-in");
    w.click("Cancel");
    assert_eq!(ticked(&mut w), [2, 4]);
    w.click("Used in ...");
    let forms::Form::UsedIn(_, place) = &mut w.app().form else { panic!("the window is open") };
    *place = " clock ".into();
    w.steps();
    w.click("Save");
    let places: Vec<i64> = w.app().data.batteries.iter().filter(|b| b.place == "clock").map(|b| b.no).collect();
    assert_eq!((places, ticked(&mut w)), (vec![2, 4], vec![]));
    assert_eq!(w.app().data.batteries.iter().map(|b| (b.no, b.note.clone(), b.model.id.clone())).collect::<Vec<_>>(), notes);
    assert!(w.app().act(|s| s.use_in(&["nobody".into()], "x")).is_none());
}

#[test]
fn a_set_that_fits_together() {
    for (name, size, theme) in [("set", [1100.0, 780.0], egui::Theme::Dark), ("set-light", [800.0, 600.0], egui::Theme::Light)] {
        let mut w = Window::demo(name, size, theme);
        w.click("Batteries");
        w.click("Find a set");
        // 5 and 6 are in the torch
        assert!(w.sees("2 % apart, they fit well") && w.sees("1720 to 1756 mAh") && w.sees("2 used in something"));
        w.shot("two");
        let top = w.h.get_by_label("4 batteries").rect().top();
        w.click("3 batteries");
        assert_eq!(w.h.get_by_label("4 batteries").rect().top(), top, "something moved");
        assert!(w.sees("Only 2 AA batteries are measured and free") && !w.sees("Take "));
        w.click("Also those that are used in something");
        assert!(w.sees("now in: torch") && !w.sees("used in something."));
        w.shot("three");
        w.click("2 batteries");
        w.click("Also those that are used in something");
        // the one that is taken gets its place, the others keep theirs
        w.click("Take 1, 2");
        assert!(w.sees("Used in, for 2 batteries"));
        let forms::Form::UsedIn(_, place) = &mut w.app().form else { panic!("the window is open") };
        *place = "radio".into();
        w.steps();
        w.click("Save");
        let there: Vec<i64> = w.app().data.batteries.iter().filter(|b| b.place == "radio").map(|b| b.no).collect();
        assert_eq!(there, [1, 2]);
        w.click("Find a set");
        assert!(w.sees("is measured and free") || w.sees("are measured and free"));
        w.click("Close");
        many(&mut w);
        w.click("Find a set");
        w.click("3 batteries");
        assert!(w.sees("Take "));
        w.shot("many");
    }
}

#[test]
fn another_computer_has_heard_the_charger_later() {
    let mut w = Window::demo("later", [1100.0, 780.0], egui::Theme::Dark);
    let mut one = w.app().shared.store().open_sessions()["1"].clone();
    let there = w.app().data.batteries.iter().find(|b| b.no == 5).expect("in the demo").id.clone();
    (one.slot, one.battery, one.mode) = ("3".into(), Some(there), "Ready".into());
    let at = w.app().shared.live().at;
    // again if a packet of the pretend charger comes just in between
    let shown = (0..5).any(|_| {
        w.app().shared.live().at = at.map(|t| t - 7200.0);
        w.app().read();
        w.app().data.later = Some((work::now() - 3600.0, [("3".to_string(), one.clone())].into()));
        w.h.run_steps(1);
        // only one slot is left, and nobody thinks that it is heard now
        w.sees(" by another computer") && w.h.query_all_by_label("empty").count() == 5 && w.h.query_all_by_label("5").count() == 2
    });
    w.shot("charger");
    assert!(shown);
    // the charger speaks here: this computer knows best
    w.app().shared.live().at = Some(work::now());
    w.steps();
    assert!(!w.sees(" by another computer") && w.h.query_all_by_label("empty").count() < 5);
}

#[test]
fn filters_and_what_is_in_the_charger() {
    let mut w = Window::demo("filters", [1100.0, 780.0], egui::Theme::Dark);
    w.click("Batteries");
    let listed = |w: &Window| {
        let is = |n: &i64| w.h.query_all_by_label(&n.to_string()).next().is_some();
        (1..=12).filter(is).collect::<Vec<i64>>()
    };
    // the filter is above the list, which has the same words
    let chip = |w: &mut Window, text: &str| {
        let top = w.h.query_all_by_label(text).min_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
        top.expect("a filter").click();
        w.steps();
    };
    assert!(!w.sees("Show all") && w.sees("slot 1, charging") && w.sees("slot 2, discharging") && w.sees("slot A, charging"));
    chip(&mut w, "AA");
    assert_eq!(listed(&w), [1, 2, 3, 4, 5, 6, 7]);
    assert!(w.sees("7 of 12"));
    chip(&mut w, "9V");
    assert_eq!(listed(&w), [1, 2, 3, 4, 5, 6, 7, 12]);
    w.shot("sizes");
    chip(&mut w, "AA");
    assert_eq!(listed(&w), [12]);
    // together with the search
    w.app().find = "torch".into();
    w.steps();
    assert!(w.sees("Nothing found.") && w.sees("Show all"));
    w.click("Show all");
    assert_eq!(listed(&w), [5, 6, 7]);
    w.app().find.clear();
    w.steps();
    chip(&mut w, "In a charger");
    assert_eq!(listed(&w), [1, 3, 6, 12]);
    // by slot, whatever the numbers are
    assert_eq!(w.first(&["slot 1, charging", "slot 2, discharging"]), "slot 2, discharging");
    w.click("In the charger");
    assert_eq!(w.first(&["slot 1, charging", "slot 2, discharging"]), "slot 1, charging");
    w.shot("inside");
    // nobody hears the charger: it doesn't look as if this were now
    let at = w.app().shared.live().at;
    // again if a packet of the pretend charger comes just in between
    let old = (0..5).any(|_| {
        w.app().shared.live().at = at.map(|t| t - 600.0);
        w.h.run_steps(1);
        w.sees("was in slot 1, ") && !w.sees("slot 1, charging")
    });
    w.shot("asleep");
    assert!(old);
    w.app().shared.live().at = at;
    w.steps();
    w.click("slot 2, discharging");
    let id = w.app().shared.store().open_sessions()["2"].id.clone();
    assert!(w.app().page == Page::Charger && w.app().battery.is_none() && w.app().chosen == [id]);
    // what is printed on it, and what it held before
    assert!(w.sees("label 2600 mAh") && w.sees("held 1756 mAh, "));
}

/// More batteries than in the demo: 60 of 8 types, some good, some not, some not measured. They stay until the store changes.
fn many(w: &mut Window) {
    let d = &mut w.app().data;
    let one = d.batteries[0].clone();
    let types = [
        ("Acme", "Ready", "AA", 2000, 0.93),
        ("Voltina", "Power", "AA", 2600, 0.66),
        ("Acme", "Ready", "AAA", 800, 0.88),
        ("Voltina", "Block", "9V", 200, 0.0),
        ("Ampere", "Long Life", "AAA", 950, 0.77),
        ("Kilo", "Everyday", "AA", 2100, 0.84),
        ("Ohm & Sons", "Rechargeable with a long name", "D", 8000, 0.58),
        ("Zed", "Eco", "C", 4000, 0.71),
    ];
    (d.batteries, d.capacities) = Default::default();
    for no in 1..=60i64 {
        let (vendor, name, size, rated, part) = types[(no % 11 % 8) as usize];
        let id = format!("{vendor} {name} {size}");
        let model = Model { id, vendor: vendor.into(), name: name.into(), size: size.into(), tech: "NiMH".into(), rated };
        let b = Battery { id: format!("b{no}"), no, model, retired: no == 60, place: String::new(), note: String::new(), ..one.clone() };
        if part > 0.0 && no % 4 != 0 {
            d.capacities.insert(b.id.clone(), rated as f64 * (part + ((no * 5) % 13 - 6) as f64 * 0.015));
        }
        d.batteries.push(b);
    }
    d.by_id = d.batteries.iter().enumerate().map(|(i, b)| (b.id.clone(), i)).collect();
}

#[test]
fn the_whole_fleet() {
    for (name, size, theme) in [("fleet", [1100.0, 1500.0], egui::Theme::Dark), ("fleet-light", [800.0, 1700.0], egui::Theme::Light)] {
        let mut w = Window::demo(name, size, theme);
        w.click("Fleet");
        let measured = if size[0] < 900.0 { "4 of 12 done" } else { "4 of 12 are measured" };
        assert!(w.sees("Types, the best first") && w.sees(measured) && w.sees("nothing measured yet"));
        w.shot("demo");
        many(&mut w);
        w.steps();
        assert!(w.sees("and 1 retired") && w.sees("Vendors: others"));
        w.shot("many");
        // every state of health has a number that opens the list
        let data = &w.app().data;
        let (health, all) = (crate::fleet::Fleet::new(&data.batteries, &data.capacities).health, data.batteries.len());
        for (name, count) in ["Good", "Weak", "Worn out", "To measure"].into_iter().zip(health) {
            w.click("Fleet");
            w.click(&format!("Show: {name}"));
            assert!(count > 0 && w.app().page == Page::Batteries && w.sees(&format!("{count} of {all}")), "{name}: {count} of {all}");
        }
        // the small vendors that share a part of the cake
        w.click("Fleet");
        w.click("Vendors: others");
        let small =
            w.app().data.batteries.iter().filter(|b| !b.retired && ["Ohm & Sons", "Zed"].contains(&b.model.vendor.as_str())).count();
        assert!(small > 0 && w.app().page == Page::Batteries && w.sees(&format!("{small} of {all}")));
        w.shot("others");
        w.click("Other vendors");
        assert!(!w.sees("Other vendors") && !w.sees(&format!("{small} of {all}")));
    }
}

#[test]
fn from_the_fleet_to_the_list() {
    let mut w = Window::demo("fleet-list", [1100.0, 1300.0], egui::Theme::Dark);
    let listed = |w: &Window| {
        let is = |n: &i64| w.h.query_all_by_label(&format!("Choose {n}")).next().is_some();
        (1..=12).filter(is).collect::<Vec<i64>>()
    };
    // a retired one is counted nowhere, and never in the lists that open
    let mut b = w.app().data.batteries.iter().find(|b| b.no == 4).expect("in the demo").clone();
    b.retired = true;
    w.app().act(|s| s.save_battery(&b));
    // what was looked for before doesn't hide anything
    w.app().find = "torch".into();
    for (what, numbers) in [
        ("Show: Batteries", vec![1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12]),
        ("Show: To measure", vec![3, 7, 8, 9, 10, 11, 12]),
        ("Sizes: AA", vec![1, 2, 3, 5, 6, 7]),
        ("Vendors: Voltina", vec![5, 6, 7, 12]),
        ("Type: Acme Ready AA 2000", vec![1, 2, 3]),
    ] {
        w.click("Fleet");
        w.click(what);
        assert!(w.app().page == Page::Batteries && w.sees(&format!("{} of 12", numbers.len())), "{what}");
        assert_eq!(listed(&w), numbers, "{what}");
        w.shot(what.split(' ').next_back().expect("a word"));
    }
    // back to the page, and from a tile to its battery
    w.press(egui::PointerButton::Extra1);
    assert!(w.app().page == Page::Fleet);
    w.click("Battery 6");
    let id = w.app().battery.clone();
    assert_eq!(w.app().data.battery(id.as_deref()).map(|b| b.no), Some(6));
    w.click("Batteries");
    w.click("Show all");
    assert_eq!(listed(&w).len(), 12);
    // a filter that has nothing to do any more goes away
    w.click("Without retired");
    assert_eq!(listed(&w).len(), 11);
    b.retired = false;
    w.app().act(|s| s.save_battery(&b));
    w.steps();
    assert!(listed(&w).len() == 12 && !w.sees("Show all"));
}

#[test]
fn only_the_rows_scroll() {
    for (name, size) in [("rows", [1100.0, 780.0]), ("rows-small", [800.0, 520.0])] {
        let mut w = Window::demo(name, size, egui::Theme::Dark);
        let all = w.app().data.sessions.clone();
        let long = |w: &mut Window| {
            let more =
                (0..5).flat_map(|n| all.iter().map(move |s| battery_core::store::Session { id: format!("{}-{n}", s.id), ..s.clone() }));
            w.app().data.sessions = more.collect();
            many(w);
            w.steps();
        };
        for (page, stays, column) in [("Batteries", "Find a set", "Health"), ("History", "Capacity", "Program")] {
            w.click(page);
            long(&mut w);
            let at = |w: &Window, t: &str| w.h.get_by_label(t).rect().top();
            let before = (at(&w, stays), at(&w, column));
            w.shot(page);
            let rows = |w: &Window| (1..=60).filter(|n| w.h.query_all_by_label(&n.to_string()).next().is_some()).collect::<Vec<i64>>();
            let first = rows(&w);
            w.h.hover_at(egui::pos2(400.0, size[1] - 120.0));
            for _ in 0..40 {
                w.h.event(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -200.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: Default::default(),
                });
                w.steps();
            }
            assert_eq!((at(&w, stays), at(&w, column)), before, "{page} moved");
            if page == "Batteries" {
                assert!(first.contains(&1) && !first.contains(&60) && rows(&w).contains(&60) && !rows(&w).contains(&1), "{:?}", rows(&w));
            }
            w.shot(&format!("{page}-end"));
        }
    }
}

#[test]
fn wider_columns() {
    let mut w = Window::demo("widths", [1100.0, 780.0], egui::Theme::Dark);
    w.click("Batteries");
    let left = |w: &Window, title: &str| w.h.get_by_label(title).rect().left();
    let before = (left(&w, "Size"), left(&w, "Health"), left(&w, "Note"));
    let y = w.h.get_by_label("Size").rect().center().y;
    let mouse = |w: &mut Window, x: f32, pressed: Option<bool>| {
        let pos = egui::pos2(x, y);
        w.h.event(egui::Event::PointerMoved(pos));
        if let Some(pressed) = pressed {
            w.h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        }
        w.h.run_steps(2);
    };
    // the border lies in the middle of the gap before the next title
    let border = before.0 - 4.0;
    mouse(&mut w, border, Some(true));
    mouse(&mut w, border + 50.0, None);
    mouse(&mut w, border + 80.0, None);
    assert!(w.app().shared.store().setting("columns").unwrap().is_none(), "not while it is moved");
    mouse(&mut w, border + 80.0, Some(false));
    w.steps();
    assert!((left(&w, "Size") - before.0 - 80.0).abs() < 2.0, "{} {}", before.0, left(&w, "Size"));
    assert!((left(&w, "Health") - before.1 - 80.0).abs() < 2.0);
    assert!(w.app().order.is_empty(), "sorted");
    w.shot("dragged");
    // kept for the next start
    let shared = w.app().shared.clone();
    assert_eq!(App::new(shared).widths, w.app().widths);
    assert!(w.app().widths["batteries"].contains_key("Battery"));
    // the title still sorts
    w.click("Size");
    assert_eq!(w.app().order["batteries"], (2, false));
    // back to the automatic widths
    let pos = egui::pos2(border + 80.0, y);
    mouse(&mut w, pos.x, None);
    // all at once: a step of the test is too slow for a double click
    for pressed in [true, false, true, false] {
        let event = egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        w.h.input_mut().events.push(event);
    }
    w.steps();
    assert_eq!((left(&w, "Size"), left(&w, "Health"), left(&w, "Note")), before);
    assert_eq!(w.app().shared.store().setting("columns").unwrap().as_deref(), Some(r#"{"batteries":{}}"#));
}

#[test]
fn a_very_wide_window() {
    let mut w = Window::demo("wide", [2200.0, 700.0], egui::Theme::Dark);
    w.click("Batteries");
    w.shot("batteries");
    w.click("History");
    w.shot("history");
}

#[test]
fn a_cable_without_driver() {
    let mut w = Window::demo("driver", [1100.0, 780.0], egui::Theme::Dark);
    assert!(!w.sees("Install the driver"));
    w.app().shared.live().cable = Some(battery_core::port::Cable::NoDriver);
    w.steps();
    assert!(w.sees("Windows has no driver for it") && w.sees("Install the driver"));
    w.shot("missing");
    // not the button: that would really install it
    let (tell, hear) = std::sync::mpsc::channel();
    w.app().driver = Some(hear);
    w.steps();
    assert!(w.sees("is installing the driver") && !w.sees("Install the driver"));
    // the pretend charger goes on in the meantime, and the cable stays as it is
    std::thread::sleep(Duration::from_millis(1200));
    tell.send(Err("no".into())).unwrap();
    w.steps();
    assert!(w.sees("could not be installed: no.") && w.sees("Install the driver"));
    w.app().shared.live().cable = Some(battery_core::port::Cable::Connected);
    w.steps();
    assert!(!w.sees("Install the driver"));
}

#[test]
fn several_slots() {
    let mut w = Window::demo("several", [1100.0, 780.0], egui::Theme::Dark);
    let click = |w: &mut Window, slot: &str, modifiers: egui::Modifiers| {
        let pos = w.h.get_by_label(&format!("Slot {slot}")).rect().left_center() - egui::vec2(30.0, -60.0);
        w.h.event_modifiers(egui::Event::PointerMoved(pos), modifiers);
        for pressed in [true, false] {
            w.h.event_modifiers(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers }, modifiers);
        }
        w.steps();
    };
    // from the top
    let shown = |w: &Window| {
        let mut all: Vec<(f32, &str)> = ["1", "2", "3", "A"]
            .iter()
            .filter_map(|s| Some((w.h.query_by_label_contains(&format!("Slot {s}, "))?.rect().top(), *s)))
            .collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.into_iter().map(|x| x.1).collect::<String>()
    };
    let (ctrl, none) = (egui::Modifiers::CTRL | egui::Modifiers::COMMAND, egui::Modifiers::NONE);
    let before = w.places();
    click(&mut w, "3", none);
    assert_eq!(shown(&w), "3");
    // the order is that of the slots
    click(&mut w, "A", ctrl);
    click(&mut w, "1", ctrl);
    assert_eq!((shown(&w), w.app().curves.len()), ("13A".into(), 3));
    assert_eq!(w.places(), before, "something moved when batteries were chosen");
    w.shot("three");
    // an empty slot changes nothing, a chosen one is taken out again
    click(&mut w, "4", ctrl);
    click(&mut w, "3", ctrl);
    assert_eq!((shown(&w), w.app().curves.len()), ("1A".into(), 2));
    // each group closes itself only
    w.h.query_all_by_label("Close").next().expect("two of them").click();
    w.steps();
    assert_eq!(shown(&w), "A");
    // without Ctrl: only this one, also when it was chosen with others; and once more closes it
    click(&mut w, "2", ctrl);
    assert_eq!(shown(&w), "2A");
    click(&mut w, "2", none);
    assert_eq!(shown(&w), "2");
    click(&mut w, "2", none);
    assert!(shown(&w).is_empty() && w.sees("Ctrl + click"));
    // all of them are open again after coming back
    click(&mut w, "1", none);
    click(&mut w, "2", ctrl);
    w.click("Batteries");
    assert!(w.app().chosen.is_empty());
    w.press(egui::PointerButton::Extra1);
    assert_eq!(shown(&w), "12");
}

#[test]
fn a_broker_for_home_assistant() {
    let mut w = Window::demo("broker", [1100.0, 1500.0], egui::Theme::Dark);
    w.click("Settings");
    assert!(w.sees("Home Assistant") && !w.sees("Password"));
    w.click("Set up");
    w.click("Connect");
    assert!(w.sees("an address and a port are needed"));
    w.click("encrypted");
    assert!(w.sees("everybody in the network can read the password"));
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    drop(l);
    w.app().broker.as_mut().unwrap().enter("127.0.0.1", port);
    w.click("Connect");
    let start = Instant::now();
    while !w.sees("nobody listens") {
        assert!(start.elapsed() < Duration::from_secs(10), "no answer");
        std::thread::sleep(Duration::from_millis(50));
        w.steps();
    }
    w.shot("wrong");
    w.click("Cancel");
    assert!(w.sees("Set up"));
}

#[test]
fn a_newer_release() {
    let mut w = Window::demo("newer", [1100.0, 1300.0], egui::Theme::Dark);
    let newest = |w: &mut Window, v: &str| {
        w.app().act(|s| s.set(newer::NEWEST, v));
        w.steps();
    };
    for quiet in [env!("CARGO_PKG_VERSION"), "0.1.0", "nonsense", "99.0.0-test.5"] {
        newest(&mut w, quiet);
        assert!(!w.sees("is out. You have"), "{quiet}");
    }
    newest(&mut w, "99.9.0");
    // one in the demo is discharging
    assert!(w.sees("Version 99.9.0 is out") && w.sees("Better wait"));
    w.shot("note");
    w.click("Close");
    assert!(!w.sees("is out. You have"));
    newest(&mut w, "99.10.0");
    assert!(w.sees("Version 99.10.0 is out"));
    w.click("Settings");
    w.shot("settings");
    w.click("Tell me when there is a newer version");
    assert!(!w.sees("is out. You have"));
}

#[test]
fn an_older_app_or_program() {
    use battery_core::pair::Version;
    let mut w = Window::demo("versions", [1100.0, 780.0], egui::Theme::Dark);
    let app_is = |w: &mut Window, v: Option<Version>| {
        w.app().shared.live().phone.version = v;
        w.steps();
    };
    let (older, newer) =
        ("The app on the phone is older", "This program is older than the app on the phone. Install the newer one, but wait");
    for same in [None, Some(Version::own())] {
        app_is(&mut w, same);
        assert!(!w.sees("older"));
    }
    app_is(&mut w, Some(Version::OLD));
    assert!(w.sees(older));
    w.shot("app");
    w.click("OK");
    assert!(!w.sees("older"));
    // closed is closed for these two only
    app_is(&mut w, Version::from_text("1 99.0.0"));
    assert!(w.sees(newer));
    w.shot("program");
    app_is(&mut w, Some(Version::OLD));
    assert!(!w.sees("older"));
}

#[test]
fn nothing_is_filled_where_nobody_listened() {
    // more points than pixels, hours without any, and then a current at once
    let one = |i: u32| {
        let (hours, a) =
            if i < 900 { (f64::from(i) * 0.01, 0.0) } else { (15.0 + f64::from(i - 900) * 0.001, if i == 900 { 0.0 } else { 1.0 }) };
        let mode = "Ready".to_string();
        battery_core::store::Sample { t: hours * 3600.0, v: 1.4, a, charged: 1800.0, discharged: 1100.0, mode, temperature: None }
    };
    let all: Vec<_> = (0..1000).map(one).collect();
    let _turn = ONE_BY_ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = Harness::builder().with_size([1200.0, 300.0]).wgpu().build_ui(move |ui| {
        draw::style(ui.ctx());
        draw::Curves::new(&draw::tests::session(), &all).show(ui, draw::Dates::Words);
    });
    h.run_steps(3);
    let picture = h.render().expect("a picture");
    if let Ok(dir) = std::env::var("SHOTS") {
        picture.save(format!("{dir}/gap.png")).expect("saved");
    }
    // the lines and the marks are blue or green, but no column of the picture is blue for long, except where the current jumps
    let like = |x, y, c: egui::Color32| picture.get_pixel(x, y).0[..3].iter().zip(c.to_array()).all(|(a, b)| a.abs_diff(b) < 12);
    let blue = |x: u32, y: u32| like(x, y, draw::BLUE) || like(x, y, draw::GREEN);
    let long = (0..picture.width()).filter(|x| (0..picture.height()).filter(|y| blue(*x, *y)).count() > 40).count();
    assert!(long < 12, "{long} columns are filled");
}

/// The pictures in the README (those of the app: tools/phone-pictures.sh): SHOTS=$PWD/docs cargo test -p battery-manager pictures -- --ignored
#[test]
#[ignore = "only makes pictures"]
fn pictures_for_the_readme() {
    let Ok(dir) = std::env::var("SHOTS") else { return };
    let save = |w: &mut Window, name: &str| {
        w.h.event(egui::Event::PointerGone);
        w.steps();
        let mut p = w.h.render().expect("a picture");
        // the edge around the window is transparent, and white on some pages
        let back = *p.get_pixel(10, 10);
        p.pixels_mut().filter(|x| x.0[3] < 255).for_each(|x| *x = back);
        p.save(format!("{dir}/{name}.png")).expect("saved");
    };
    let mut w = Window::demo("readme", [1100.0, 875.0], egui::Theme::Dark);
    let slot = w.app().shared.store().open_sessions()["2"].id.clone();
    w.app().chosen = vec![slot];
    w.steps();
    save(&mut w, "charger");
    w.h.set_size(egui::vec2(1100.0, 820.0));
    w.click("Batteries");
    save(&mut w, "batteries");
    w.h.set_size(egui::vec2(1100.0, 780.0));
    let battery = w.app().shared.store().open_sessions()["2"].battery.clone();
    w.app().battery = battery;
    w.steps();
    save(&mut w, "battery");
    w.h.set_size(egui::vec2(1100.0, 1290.0));
    w.click("Fleet");
    many(&mut w);
    save(&mut w, "fleet");
}
