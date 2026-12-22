//! Hunt0190 area D (editor review UI) failing proofs.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use crate::comments_panel::{CommentsPanelState, grouped_comments};
use crate::dock::Panel;
use crate::panels;
use crate::test_harness::TestHarness;
use coursecraft_course::{Comment, CommentStatus, Course};
use coursecraft_engine::Session;

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");
const HEADER: &str = "comment_id,reply_to,slide_id,slide,layer,x,y,time_ms,reviewer,date,comment,status,course_id,course_version";

fn comment(id: &str, slide_id: &str, text: &str) -> Comment {
    Comment {
        id: id.to_owned(),
        reply_to: None,
        slide_id: slide_id.to_owned(),
        layer_id: None,
        x: Some(640.0),
        y: Some(160.0),
        time_ms: None,
        reviewer: "Sam".to_owned(),
        date: "2026-12-21T10:00:00Z".to_owned(),
        text: text.to_owned(),
        status: CommentStatus::Open,
        round: 1,
        source_course_id: "hello-course".to_owned(),
        source_course_version: "1".to_owned(),
    }
}

fn harness_with(comments: Vec<Comment>) -> TestHarness {
    let mut course = Course::from_json(HELLO_COURSE).unwrap();
    course.comments = comments;
    let mut h = TestHarness::new_with_size(course, (1600.0, 1400.0));
    h.editor.ui.ribbon.visible = true;
    for _ in 0..3 {
        h.idle_frame();
    }
    h
}

/// Finding 1: in the default docked layout the Comments tab sits in the right
/// inspector group from launch, so `is_shown` is already true while the tab is
/// hidden; the first View › Comments click closes the hidden tab instead of
/// showing the panel.
#[test]
fn hunt0190_d_docked_view_comments_first_click_closes_hidden_tab() {
    let mut course = Course::from_json(HELLO_COURSE).unwrap();
    course.comments = vec![comment("a", "s-intro", "dock me")];
    let mut h = TestHarness::new_with_config(
        course,
        (1600.0, 1100.0),
        coursecraft_render::ThemeMode::Dark,
        1.0,
        true,
    );
    h.editor
        .set_layout_prefs(&crate::dock::LayoutPrefs::default());
    for _ in 0..4 {
        h.idle_frame();
    }
    let view = h.find_text("View").expect("View tab");
    h.click_at(view);
    for _ in 0..2 {
        h.idle_frame();
    }
    let comments = h
        .find_texts("Comments")
        .into_iter()
        .find(|p| p.y < 120.0)
        .expect("View › Comments ribbon button");
    h.click_at(comments);
    for _ in 0..3 {
        h.idle_frame();
    }
    assert!(
        panels::is_shown(&h.editor, Panel::Comments)
            && h.editor.ui.dock.rect(Panel::Comments).is_some()
            && h.find_text("dock me").is_some(),
        "the first View › Comments click must show the panel, not close its hidden tab"
    );
}

/// Finding 2: re-importing the exact same other-course CSV (every row is an
/// identical duplicate) still stages the other-course warning, whose count
/// disagrees with the summary's `From another course: 0`.
#[test]
fn hunt0190_d_reimport_other_course_csv_warns_for_identical_duplicates() {
    let mut h = harness_with(vec![]);
    let csv = format!(
        "{HEADER}\nfb1,,s-intro,Slide 1: Welcome,,10,20,,Sam,2026-12-21T10:00:00Z,Fix,open,another-course,1\n"
    );
    h.editor.import_feedback_csvs(vec![csv.clone()]);
    h.editor.confirm_pending_feedback_import();
    let first = h.editor.ui.feedback_report.clone().expect("first report");
    assert_eq!((first.new_count, first.other_course), (1, 1));
    h.editor.import_feedback_csvs(vec![csv]);
    assert!(
        h.editor.ui.pending_feedback_import.is_none(),
        "a batch of identical duplicates imports nothing, so it must not warn about another course"
    );
}

/// Finding 3: a positioned comment with finite but huge slide coordinates
/// (accepted by comments.import_csv and validation) is silently skipped by
/// canvas_pins because the f32 conversion becomes infinite before clamping;
/// the comment gets no pin on the canvas at all.
#[test]
fn hunt0190_d_extreme_position_comment_has_no_pin() {
    let mut h = harness_with(vec![]);
    let csv = format!(
        "{HEADER}\nfb1,,s-intro,Slide 1: Welcome,,1e300,20,,Sam,2026-12-21T10:00:00Z,Far,open,hello-course,1\n"
    );
    h.editor.import_feedback_csvs(vec![csv]);
    let report = h.editor.ui.feedback_report.clone().expect("report");
    assert_eq!((report.new_count, report.rejected_count), (1, 0));
    assert_eq!(h.editor.session.course.comments[0].x, Some(1.0e300));
    h.editor.selection.slide = "s-intro".into();
    for _ in 0..3 {
        h.idle_frame();
    }
    assert_eq!(
        h.editor.ui.comment_pin_rects.len(),
        1,
        "a visible, accepted positioned comment must draw a pin (clamped to the slide), not vanish"
    );
}

/// Finding 4: jumping to a comment whose slide_id is a master puts the master
/// id in selection.slide while leaving master_view false, so the editor renders
/// and edits the master in normal mode instead of entering Master View.
#[test]
fn hunt0190_d_master_slide_comment_jump_enters_normal_mode() {
    let mut s = Session::new(Course::from_json(HELLO_COURSE).unwrap());
    let added = s.execute("master.add", &serde_json::json!({})).unwrap();
    let master_id = added.get("id").and_then(|v| v.as_str()).unwrap().to_owned();
    s.course
        .comments
        .push(comment("m1", &master_id, "master note"));
    let mut h = TestHarness::new_with_size(s.course.clone(), (1600.0, 1400.0));
    h.editor.ui.ribbon.visible = true;
    for _ in 0..3 {
        h.idle_frame();
    }
    let target = h.editor.session.course.comment("m1").unwrap().clone();
    h.editor.jump_to_comment(&target);
    for _ in 0..2 {
        h.idle_frame();
    }
    assert_eq!(h.editor.selection.slide, master_id);
    assert!(
        h.editor.ui.master_view,
        "a comment on a master slide must open Master View, not normal mode with a master as the slide"
    );
}

/// Finding 5: the Comments panel takes a visible freeze with 10k comments,
/// and `distinct_reviewers` (called every frame) is quadratic in the number of
/// unique reviewers.
#[test]
fn hunt0190_d_comments_panel_10k_comments_hangs() {
    let course_with_reviewers = |count: usize| {
        let comments: Vec<Comment> = (0..count)
            .map(|i| {
                let mut c = comment(&format!("c{i}"), "s-intro", "row");
                c.reviewer = format!("reviewer-{i}");
                c
            })
            .collect();
        let mut course = Course::from_json(HELLO_COURSE).unwrap();
        course.comments = comments;
        course
    };
    let large_course = course_with_reviewers(10_000);
    assert_eq!(
        crate::comments_panel::distinct_reviewers(&large_course).len(),
        10_000
    );

    // Growth, not a wall-clock limit: four times the unique reviewers must
    // not take more than about eight times as long (best of 3). The smaller
    // time is floored at 50 ms, so the larger run may take up to 400 ms
    // before this fails: scheduling noise of a few ms on a machine several
    // times slower cannot trip it at these sizes. A quadratic scan at
    // 40,000 reviewers still takes far longer than that.
    let measure = |course: &Course| {
        (0..3)
            .map(|_| {
                let started = Instant::now();
                let _ = crate::comments_panel::distinct_reviewers(course);
                started.elapsed()
            })
            .min()
            .unwrap_or_default()
    };
    let small_course = course_with_reviewers(10_000);
    let growth_large_course = course_with_reviewers(40_000);
    let small = measure(&small_course).max(Duration::from_millis(50));
    let large = measure(&growth_large_course).max(Duration::from_millis(50));
    assert!(
        large <= small * 8,
        "distinct_reviewers grew faster than the reviewers: 10000 took {small:?}, 40000 took {large:?}"
    );

    let mut h = TestHarness::new_with_size(large_course, (1600.0, 1400.0));
    h.editor.ui.ribbon.visible = true;
    for _ in 0..3 {
        h.idle_frame();
    }
    panels::open_at(&mut h.editor, Panel::Comments, None);
    let frame_start = Instant::now();
    h.idle_frame();
    let frame_elapsed = frame_start.elapsed();
    let drawn_rows = h.editor.ui.comments_panel.row_heights.len();
    assert!(
        drawn_rows > 0 && drawn_rows < 200,
        "expected viewport culling to draw only rows near the viewport, drew {drawn_rows} of 10000"
    );
    // Hang guard only: the `distinct_reviewers` growth check and the
    // viewport-culled `drawn_rows` bound above pin the per-frame work.
    assert!(
        frame_elapsed < Duration::from_secs(10),
        "one Comments panel frame took {frame_elapsed:?}"
    );
}

/// Finding 6: the Comments panel slide heading hardcodes `Slide {n}: {name}`
/// without `tl!`, so it stays English under the pseudo locale (and in every
/// translated catalog).
#[test]
fn hunt0190_d_comments_panel_slide_heading_unlocalized() {
    crate::i18n::set_current(crate::i18n::Lang::PSEUDO);
    let mut course = Course::from_json(HELLO_COURSE).unwrap();
    course.comments = vec![comment("a", "s-intro", "hi")];
    let label = grouped_comments(&course, &CommentsPanelState::default())[0]
        .label
        .clone();
    crate::i18n::set_current(crate::i18n::Lang::EN);
    assert!(
        label.starts_with('⟦'),
        "the slide group heading is drawn without tl!: {label:?}"
    );
}

/// Finding 7: docs/ui/feature-parity.md changed a row in Player, preview,
/// publish from 🚫 to ✅ without updating that row's summary counts (and the
/// total row), so the summary tables do not match the rows below them.
#[test]
fn hunt0190_d_docs_feature_parity_summary_stale() {
    let doc = include_str!("../../../docs/ui/feature-parity.md");
    let mut in_section = false;
    let mut header_seen = false;
    let mut actual = [0usize; 4]; // ✅ 🟡 ⛔ 🚫/—
    let mut summary = None;
    for line in doc.lines() {
        if line.starts_with("## ") {
            in_section = line.starts_with("## Player, preview, publish");
            header_seen = false;
            continue;
        }
        if !line.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        if cells.first() == Some(&"Player, preview, publish") {
            summary = Some(cells);
            continue;
        }
        if !in_section {
            continue;
        }
        if cells.first() == Some(&"Feature") {
            header_seen = true;
            continue;
        }
        if !header_seen
            || cells
                .iter()
                .all(|c| c.chars().all(|ch| ch == '-' || ch == ':'))
        {
            continue;
        }
        let status = cells.get(2).copied().unwrap_or("");
        if status.starts_with('✅') {
            actual[0] += 1;
        } else if status.starts_with('🟡') {
            actual[1] += 1;
        } else if status.starts_with('⛔') {
            actual[2] += 1;
        } else if status.starts_with('🚫') || status.starts_with('—') {
            actual[3] += 1;
        }
    }
    let summary = summary.expect("summary row");
    let shown: Vec<usize> = summary[1..=4]
        .iter()
        .map(|v| v.parse::<usize>().unwrap())
        .collect();
    assert_eq!(
        shown, actual,
        "summary row {summary:?} does not match the Player, preview, publish table rows ({actual:?})"
    );
}
