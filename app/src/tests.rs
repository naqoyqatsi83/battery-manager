//! Clicks through the window with the pretend charger, without a screen. With SHOTS=<folder> it also saves pictures.
use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Windows draws without a screen by its own renderer (WARP), and that crashes when several windows use it at once.
static ONE_BY_ONE: Mutex<()> = Mutex::new(());

struct Window {
    h: Harness<'static, Option<App>>,
    name: &'static str,
    /// The last field: the next one starts when the window is gone.
    _turn: Option<MutexGuard<'static, ()>>,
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
        let turn = cfg!(windows).then(|| ONE_BY_ONE.lock().unwrap_or_else(|e| e.into_inner()));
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
    w.app().session = Some(old.clone());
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
    w.app().session = Some(old.clone());
    w.steps();
    w.click("Remove");
    w.confirm();
    w.click("Removed (1)");
    w.app().session = Some(old);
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
    tell.send(Err("no".into())).unwrap();
    w.steps();
    assert!(w.sees("could not be installed: no.") && w.sees("Install the driver"));
    w.app().shared.live().cable = Some(battery_core::port::Cable::Connected);
    w.steps();
    assert!(!w.sees("Install the driver"));
}
