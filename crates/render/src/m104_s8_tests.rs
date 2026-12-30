//! M104 s8: player chrome mirrors for right-to-left courses.
//!
//! With `Player.RightToLeft` true the menu drawer docks at the right, the
//! strip order mirrors (Next left of Previous), and seek tracks fill from
//! the right. Arrow keys keep their meaning. LTR courses are unchanged.

use crate::focus::ChromeButton;
use crate::view::SlideView;
use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};
use egui::{Event, Pos2, Rect, Vec2, pos2, vec2};

const HELLO_JSON: &str = include_str!("../../../examples/hello-course/course.json");

struct Harness {
    ctx: egui::Context,
    frame: crate::player_frame::PlayerFrame,
    view: SlideView,
    size: Vec2,
    time: f64,
}

impl Harness {
    fn new(width: f32, height: f32) -> Self {
        let ctx = egui::Context::default();
        crate::install_fonts(&ctx);
        Self {
            ctx,
            frame: crate::player_frame::PlayerFrame::new(),
            view: SlideView::new(),
            size: vec2(width, height),
            time: 0.0,
        }
    }

    fn run(&mut self, player: &Player<'_>, events: Vec<Event>) -> crate::player_frame::FrameOutput {
        self.time += 0.1;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut output = crate::player_frame::FrameOutput::default();
        let frame = &mut self.frame;
        let view = &mut self.view;
        let full = self.ctx.run_ui(raw, |ui| {
            crate::set_text_language(ui.ctx(), player.course().language.as_deref());
            output = frame.show(ui, player, view, None);
        });
        full.drop_without_applying_deltas();
        output
    }
}

fn key(key: egui::Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    }
}

fn player_with_language(language: Option<&str>) -> Player<'static> {
    let mut course = Course::from_json(HELLO_JSON).expect("valid course");
    course.language = language.map(str::to_owned);
    let boxed: &'static Course = Box::leak(Box::new(course));
    let mut player = Player::new(boxed).expect("valid player");
    player.handle(&Input::Start);
    player
}

fn player_with(course: Course) -> Player<'static> {
    let boxed: &'static Course = Box::leak(Box::new(course));
    let mut player = Player::new(boxed).expect("valid player");
    player.handle(&Input::Start);
    player
}

#[test]
fn m104_s8_rtl_menu_drawer_is_on_the_right_half() {
    let player = player_with_language(Some("ar"));
    let mut harness = Harness::new(1280.0, 720.0);
    harness.run(&player, Vec::new());
    harness.frame.open_drawer();
    harness.run(&player, Vec::new());
    harness.run(&player, Vec::new());
    let drawer = harness.frame.drawer_rect().expect("drawer is painted");
    assert!(
        drawer.center().x > 640.0,
        "RTL drawer should sit on the right half, got {drawer:?}"
    );
    assert!(drawer.right() <= 1280.0);
}

#[test]
fn m104_s8_ltr_menu_drawer_stays_on_the_left_half() {
    let player = player_with_language(Some("en"));
    let mut harness = Harness::new(1280.0, 720.0);
    harness.run(&player, Vec::new());
    harness.frame.open_drawer();
    harness.run(&player, Vec::new());
    harness.run(&player, Vec::new());
    let drawer = harness.frame.drawer_rect().expect("drawer is painted");
    assert!(
        drawer.center().x < 640.0,
        "LTR drawer should stay on the left half, got {drawer:?}"
    );
}

#[test]
fn m104_s8_rtl_next_is_left_of_previous() {
    let player = player_with_language(Some("he-IL"));
    let mut harness = Harness::new(1280.0, 720.0);
    harness.run(&player, Vec::new());
    let previous = harness
        .frame
        .chrome_rect(&ChromeButton::Previous)
        .expect("previous button is laid out");
    let next = harness
        .frame
        .chrome_rect(&ChromeButton::Next)
        .expect("next button is laid out");
    assert!(
        next.center().x < previous.center().x,
        "RTL Next ({next:?}) should be left of Previous ({previous:?})"
    );
}

#[test]
fn m104_s8_ltr_next_is_right_of_previous() {
    let player = player_with_language(Some("en"));
    let mut harness = Harness::new(1280.0, 720.0);
    harness.run(&player, Vec::new());
    let previous = harness
        .frame
        .chrome_rect(&ChromeButton::Previous)
        .expect("previous button is laid out");
    let next = harness
        .frame
        .chrome_rect(&ChromeButton::Next)
        .expect("next button is laid out");
    assert!(
        next.center().x > previous.center().x,
        "LTR Next ({next:?}) should be right of Previous ({previous:?})"
    );
}

#[test]
fn m104_s8_rtl_seek_fill_starts_at_the_right_edge() {
    let track = Rect::from_min_size(pos2(100.0, 20.0), vec2(200.0, 4.0));
    let fill = crate::chrome::slider_fill_rect(track, 0.25, true);
    assert_eq!(fill.right(), track.right());
    assert_eq!(fill.width(), 50.0);
    let ltr_fill = crate::chrome::slider_fill_rect(track, 0.25, false);
    assert_eq!(ltr_fill.left(), track.left());
    assert_eq!(ltr_fill.right(), 150.0);
}

#[test]
fn m104_s8_rtl_seek_bar_click_at_the_right_edge_seeks_to_the_start() {
    let seek = Rect::from_min_size(pos2(100.0, 20.0), vec2(200.0, 28.0));
    assert_eq!(
        crate::video_controls::seek_ms_from_pos_rtl(
            Pos2::new(seek.right(), seek.center().y),
            seek,
            2_000,
            10_000,
            true,
        ),
        2_000
    );
    assert_eq!(
        crate::video_controls::seek_ms_from_pos_rtl(
            Pos2::new(seek.left(), seek.center().y),
            seek,
            2_000,
            10_000,
            true,
        ),
        12_000
    );
    // LTR keeps the old mapping.
    assert_eq!(
        crate::video_controls::seek_ms_from_pos_rtl(
            Pos2::new(seek.right(), seek.center().y),
            seek,
            2_000,
            10_000,
            false,
        ),
        12_000
    );
}

#[test]
fn m104_s8_rtl_video_bar_mirrors_play_to_the_right() {
    let video = Rect::from_min_size(pos2(0.0, 0.0), vec2(320.0, 180.0));
    let rtl = crate::video_controls::video_controls_layout_rtl(video, 1.0, true)
        .expect("valid video bar");
    assert!(rtl.rtl);
    assert!(
        rtl.play_rect.center().x > video.center().x,
        "RTL play button should start at the right, got {:?}",
        rtl.play_rect
    );
    if let Some(seek_rect) = rtl.seek_rect {
        let fill = crate::chrome::slider_fill_rect(
            Rect::from_min_max(seek_rect.min, seek_rect.max),
            0.5,
            rtl.rtl,
        );
        assert_eq!(fill.right(), seek_rect.right());
    }
    let ltr = crate::video_controls::video_controls_layout(video, 1.0).expect("valid video bar");
    assert!(!ltr.rtl);
    assert!(ltr.play_rect.center().x < video.center().x);
}

#[test]
fn m104_s8_rtl_sidebar_column_docks_at_the_right() {
    let mut course = Course::from_json(HELLO_JSON).expect("valid course");
    course.language = Some("fa".to_owned());
    course.player.layout = coursecraft_course::PlayerLayout::Sidebar;
    let player = player_with(course);
    let mut harness = Harness::new(1280.0, 720.0);
    harness.run(&player, Vec::new());
    harness.run(&player, Vec::new());
    let dock = harness
        .frame
        .drawer_rect()
        .expect("sidebar column is painted");
    assert!(
        dock.center().x > 640.0,
        "RTL sidebar should dock on the right half, got {dock:?}"
    );
    let slide_rect = harness.frame.slide_rect().expect("slide is painted");
    assert!(
        slide_rect.right() <= dock.left() + 1.0,
        "slide should sit left of the RTL sidebar"
    );
}

#[test]
fn m104_s8_rtl_arrow_right_still_means_next() {
    let player = player_with_language(Some("ar"));
    let mut harness = Harness::new(1280.0, 720.0);
    harness.run(&player, Vec::new());
    let output = harness.run(&player, vec![key(egui::Key::ArrowRight)]);
    assert_eq!(
        output.inputs,
        vec![Input::Next],
        "Right arrow keeps its meaning in an RTL course"
    );
}

#[test]
fn m104_s8_rtl_chrome_language_reaches_text_layout() {
    use crate::drawer::{DrawerTab, DrawerView};
    use egui::Color32;

    let mut course = Course::from_json(HELLO_JSON).expect("course");
    course.language = Some("he".into());
    let keys = [
        "startCourse",
        "courseComplete",
        "closeWindow",
        "startOver",
        DrawerTab::Menu.label_key(),
        "captionSize",
        "captionBackground",
        super::caption_menu_choice_keys()[0],
    ];
    for (i, key) in keys.iter().enumerate() {
        course.strings.insert((*key).into(), format!("Go {i} שלום"));
    }
    let player = player_with(course);
    let ctx = Harness::new(1280.0, 720.0).ctx;
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
    let mut tabs = Vec::new();
    let full = ctx.run_ui(egui::RawInput::default(), |ui| {
        crate::set_text_language(ui.ctx(), Some("he"));
        let accent = Color32::BLUE;
        super::draw_start_gate(ui, rect, rect, None, accent, player.course());
        super::draw_ended(ui, rect, accent, player.course(), true);
        super::draw_tab_row(
            ui,
            &player,
            &[DrawerTab::Menu],
            DrawerTab::Menu,
            &mut DrawerView::default(),
            &crate::focus::FocusManager::new(),
            &mut tabs,
            accent,
            true,
        );
        super::caption_menu::draw_caption_menu(
            ui,
            &player,
            rect,
            rect,
            &mut Default::default(),
            &[],
            &mut true,
            &mut 0,
            false,
            Color32::WHITE,
            accent,
            Color32::BLACK,
        );
    });
    for key in keys {
        let label = player.course().chrome_string(key);
        let text = full
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == label => Some(t),
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {key}"));
        assert_eq!(text.galley.job.language.as_deref(), Some("he"), "{key}");
        assert_eq!(
            text.galley.job.direction,
            egui::epaint::text::TextDirection::RightToLeft,
            "{key}"
        );
        if key == DrawerTab::Menu.label_key() {
            let middle = text.pos.x + text.galley.size().x / 2.0;
            assert!((middle - tabs[0].1.center().x).abs() < 1.0);
        }
    }
    full.drop_without_applying_deltas();
    // A non-RTL course leaves the chrome exactly as before.
    let ltr = player_with_language(Some("ja"));
    assert!(!crate::chrome::player_is_rtl(&ltr));
}

fn click_events(pos: Pos2) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos),
        Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        },
        Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        },
    ]
}

fn rtl_menu_course(language: &str, light: bool) -> Course {
    let mut course = Course::from_json(HELLO_JSON).expect("valid course");
    course.language = Some(language.to_owned());
    course.title = "عنوان الدرس الطويل جداً ".repeat(8);
    course.theme.player.mode = if light {
        coursecraft_course::ChromeMode::Light
    } else {
        coursecraft_course::ChromeMode::Dark
    };
    course.theme.player.bar = coursecraft_course::Color("#F8F9FA".into());
    course.theme.player.bar_text = coursecraft_course::Color("#1D1D1F".into());
    course.theme.accent = coursecraft_course::Color("#F59E0B".into());
    course.resources.push(coursecraft_course::Resource {
        id: "res1".into(),
        title: "مورد رقم واحد طويل جداً ".repeat(6),
        target: coursecraft_course::ResourceTarget::Url {
            url: "https://example.com/resource.pdf".into(),
        },
    });
    course.glossary.push(coursecraft_course::GlossaryEntry {
        id: "g1".into(),
        term: "مصطلح ".repeat(10),
        definition: "تعريف المصطلح ".repeat(40),
    });
    course.player.show_transcript = true;
    course.scenes[0].slides[0].notes = "نص الملاحظات ".repeat(80);
    course
}

#[test]
fn hunt0180_d_rtl_chrome_sweep_tiny_huge_and_all_tabs() {
    use crate::drawer::DrawerTab;
    for &(w, h) in &[
        (200.0_f32, 100.0_f32),
        (240.0, 120.0),
        (320.0, 180.0),
        (1280.0, 720.0),
        (4000.0, 2000.0),
    ] {
        for light in [false, true] {
            let course = rtl_menu_course("ar", light);
            let player = player_with(course);
            let mut harness = Harness::new(w, h);
            harness.frame.can_speed = true;
            harness.frame.can_fullscreen = true;
            harness.frame.can_restart = true;
            harness.run(&player, Vec::new());
            harness.frame.open_drawer();
            harness.run(&player, Vec::new());
            harness.run(&player, Vec::new());
            let drawer = harness.frame.drawer_rect();
            for tab in [
                DrawerTab::Resources,
                DrawerTab::Glossary,
                DrawerTab::Transcript,
                DrawerTab::Menu,
            ] {
                if let Some(rect) = harness.frame.chrome_rect(&ChromeButton::DrawerTab(tab)) {
                    harness.run(&player, click_events(rect.center()));
                }
            }
            // glossary search clicked/focused, term row open
            if let Some(rect) = harness
                .frame
                .chrome_rect(&ChromeButton::DrawerTab(DrawerTab::Glossary))
            {
                harness.run(&player, click_events(rect.center()));
            }
            if let Some(rect) = harness
                .frame
                .chrome_rect(&ChromeButton::GlossaryTerm("g1".into()))
            {
                harness.run(&player, click_events(rect.center()));
            }
            // Notice banner and ended card on the same frame size.
            harness.frame.post_notice("تنبيه مهم ".repeat(40));
            harness.run(&player, Vec::new());
            harness.frame.ended = true;
            harness.run(&player, Vec::new());
            let _ = drawer;
        }
    }
}
