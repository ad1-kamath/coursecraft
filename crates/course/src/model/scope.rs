//! Publish scope filtering for whole-course, single-scene, or single-slide output.

use std::collections::HashSet;

use super::objects::{Link, Object, ObjectKind, StateExtraKind, TextRun};
use super::triggers::{Action, SlideTarget, Trigger};
use super::types::{Course, Slide, SlidesViewedTracking};

/// Which part of a course to publish or export.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PublishScope {
    /// Every scene and slide in the course.
    #[default]
    EntireCourse,
    /// Only the scene with this id.
    Scene(String),
    /// Only the single slide with this id (in its owning scene).
    Slide(String),
}

impl Course {
    /// Return a validated subset of this course matching `scope`.
    ///
    /// Keeps `Course::validate()` passing by clearing out-of-scope start slides,
    /// adjusting quiz/slides-viewed tracking, retaining only referenced question
    /// banks, and dropping out-of-scope navigation triggers and slide links.
    ///
    /// # Errors
    /// Returns an error if the requested scene or slide id does not exist (or if
    /// a scoped scene has no slides).
    pub fn scoped_for_publish(&self, scope: &PublishScope) -> Result<Course, String> {
        let mut scoped = match scope {
            PublishScope::EntireCourse => return Ok(self.clone()),
            PublishScope::Scene(scene_id) => {
                let scene = self
                    .scenes
                    .iter()
                    .find(|s| s.id == *scene_id)
                    .ok_or_else(|| format!("scene {scene_id:?} does not exist"))?;
                if scene.slides.is_empty() {
                    return Err(format!("scene {scene_id:?} has no slides"));
                }
                let mut course = self.clone();
                course.scenes = vec![scene.clone()];
                course
            }
            PublishScope::Slide(slide_id) => {
                let (scene, slide) = self
                    .scenes
                    .iter()
                    .find_map(|sc| {
                        sc.slides
                            .iter()
                            .find(|sl| sl.id == *slide_id)
                            .map(|sl| (sc, sl))
                    })
                    .ok_or_else(|| format!("slide {slide_id:?} does not exist"))?;
                let mut single_scene = scene.clone();
                single_scene.slides = vec![slide.clone()];
                let mut course = self.clone();
                course.scenes = vec![single_scene];
                course
            }
        };

        // Retain only question banks referenced by kept draw slides, and drop
        // broken draw references if any target a missing bank.
        let available_banks: HashSet<String> = scoped.banks.iter().map(|b| b.id.clone()).collect();
        let mut referenced_banks: HashSet<String> = HashSet::new();
        for scene in &mut scoped.scenes {
            for slide in &mut scene.slides {
                if let Some(draw) = &slide.draw {
                    if available_banks.contains(&draw.bank) {
                        referenced_banks.insert(draw.bank.clone());
                    } else {
                        slide.draw = None;
                    }
                }
            }
        }
        scoped.banks.retain(|b| referenced_banks.contains(&b.id));

        let kept_scene_ids: HashSet<String> = scoped.scenes.iter().map(|s| s.id.clone()).collect();
        let kept_slide_ids: HashSet<String> = scoped
            .scenes
            .iter()
            .flat_map(|sc| sc.slides.iter().map(|sl| sl.id.clone()))
            .chain(
                scoped
                    .banks
                    .iter()
                    .flat_map(|b| b.slides.iter().map(|sl| sl.id.clone())),
            )
            .collect();

        if scoped
            .start_slide
            .as_deref()
            .is_some_and(|id| !kept_slide_ids.contains(id))
        {
            scoped.start_slide = None;
        }

        for scene in &mut scoped.scenes {
            let scene_slides: HashSet<&str> = scene.slides.iter().map(|s| s.id.as_str()).collect();
            if scene
                .start_slide
                .as_deref()
                .is_some_and(|id| !scene_slides.contains(id))
            {
                scene.start_slide = None;
            }
        }

        adjust_tracking_for_scope(&mut scoped, &kept_slide_ids);

        for scene in &mut scoped.scenes {
            for slide in &mut scene.slides {
                clean_slide_refs(slide, &kept_slide_ids, &kept_scene_ids);
            }
        }
        for bank in &mut scoped.banks {
            for slide in &mut bank.slides {
                clean_slide_refs(slide, &kept_slide_ids, &kept_scene_ids);
            }
        }
        for master in &mut scoped.masters {
            clean_slide_refs(master, &kept_slide_ids, &kept_scene_ids);
        }
        for template in &mut scoped.templates {
            clean_slide_refs(template, &kept_slide_ids, &kept_scene_ids);
        }
        if let Some(layouts) = &mut scoped.feedback_layouts {
            clean_slide_refs(layouts, &kept_slide_ids, &kept_scene_ids);
        }

        // Review comments pinned on slides that are not kept go with them:
        // a copy scoped to one scene or slide must not carry comments (and
        // their text) from the slides it excludes. Comments on a kept master
        // stay, as masters still draw under the kept slides.
        let master_ids: HashSet<&str> = scoped.masters.iter().map(|m| m.id.as_str()).collect();
        scoped.comments.retain(|c| {
            kept_slide_ids.contains(&c.slide_id) || master_ids.contains(c.slide_id.as_str())
        });

        Ok(scoped)
    }
}

fn adjust_tracking_for_scope(course: &mut Course, kept_slide_ids: &HashSet<String>) {
    let total = course.play_slide_count();
    if let Some(SlidesViewedTracking::AtLeast { count }) = &mut course.tracking.slides_viewed
        && total > 0
        && (*count as usize) > total
    {
        *count = (total as u32).max(1);
    }

    if let Some(qt) = &mut course.tracking.quiz {
        if qt
            .slide
            .as_deref()
            .is_some_and(|id| !kept_slide_ids.contains(id))
        {
            qt.slide = None;
        }
        if !course.has_graded_questions() && course.results_slides().next().is_none() {
            course.tracking.quiz = None;
            if course.tracking.slides_viewed.is_none() {
                course.tracking.slides_viewed = Some(SlidesViewedTracking::All);
            }
        }
    }
}

fn clean_slide_refs(
    slide: &mut Slide,
    kept_slides: &HashSet<String>,
    kept_scenes: &HashSet<String>,
) {
    let slide_id = slide.id.clone();
    slide
        .triggers
        .retain(|t| trigger_in_scope(t, &slide_id, kept_slides, kept_scenes));
    for layer in &mut slide.layers {
        layer
            .triggers
            .retain(|t| trigger_in_scope(t, &slide_id, kept_slides, kept_scenes));
        for obj in &mut layer.objects {
            clean_object_links(obj, kept_slides);
        }
    }
    for obj in &mut slide.objects {
        clean_object_links(obj, kept_slides);
    }
}

fn trigger_in_scope(
    trigger: &Trigger,
    slide_id: &str,
    kept_slides: &HashSet<String>,
    kept_scenes: &HashSet<String>,
) -> bool {
    match &trigger.action {
        Action::JumpToSlide {
            target: SlideTarget::Id(id),
        } => kept_slides.contains(id),
        Action::JumpToSlide {
            target: SlideTarget::Scene(id),
        } => kept_scenes.contains(id),
        Action::LightboxSlide { slide } => slide != slide_id && kept_slides.contains(slide),
        _ => true,
    }
}

fn clean_object_links(object: &mut Object, kept_slides: &HashSet<String>) {
    visit_object_runs_mut(object, |runs| {
        for run in runs {
            if let Some(Link::Slide { slide }) = &run.link
                && !kept_slides.contains(slide)
            {
                run.link = None;
            }
        }
    });
}

fn visit_object_runs_mut(object: &mut Object, mut f: impl FnMut(&mut [TextRun])) {
    match &mut object.kind {
        ObjectKind::Text { runs, .. } | ObjectKind::Marker { runs, .. } => f(runs),
        ObjectKind::Shape {
            text: Some(shape_text),
            ..
        } => f(&mut shape_text.runs),
        ObjectKind::Path { path } => {
            if let Some(shape_text) = &mut path.text {
                f(&mut shape_text.runs);
            }
        }
        ObjectKind::Table { rows, .. } => {
            for row in rows {
                for cell in &mut row.cells {
                    f(&mut cell.runs);
                }
            }
        }
        _ => {}
    }
    for state in &mut object.states {
        if let Some(runs) = &mut state.runs {
            f(runs);
        }
        for extra in &mut state.extras {
            match &mut extra.kind {
                StateExtraKind::Text { runs, .. } => f(runs),
                StateExtraKind::Shape {
                    text: Some(shape_text),
                    ..
                } => f(&mut shape_text.runs),
                StateExtraKind::Path { path } => {
                    if let Some(shape_text) = &mut path.text {
                        f(&mut shape_text.runs);
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{QuizTracking, SCHEMA_VERSION, Severity, TrackingSettings};

    fn multi_scene_course() -> Course {
        let json = serde_json::json!({
            "schema_version": SCHEMA_VERSION,
            "id": "c-scope",
            "title": "Scope Test",
            "start_slide": "s-3",
            "tracking": {
                "quiz": { "slide": "s-4" }
            },
            "quiz": { "passing_percent": 80 },
            "scenes": [
                {
                    "id": "sc-1",
                    "title": "Scene 1",
                    "start_slide": "s-2",
                    "slides": [
                        {
                            "id": "s-1",
                            "title": "Slide 1",
                            "objects": [
                                {
                                    "id": "txt-1",
                                    "kind": {
                                        "type": "text",
                                        "text": "Go to s2 or s3",
                                        "runs": [
                                            { "text": "Go to s2", "link": { "type": "slide", "slide": "s-2" } },
                                            { "text": " or s3", "link": { "type": "slide", "slide": "s-3" } }
                                        ]
                                    },
                                    "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 40.0 }
                                }
                            ],
                            "triggers": [
                                {
                                    "when": { "event": "click", "object": "txt-1" },
                                    "action": { "action": "jump_to_slide", "target": { "id": "s-2" } }
                                },
                                {
                                    "when": { "event": "click", "object": "txt-1" },
                                    "action": { "action": "jump_to_slide", "target": { "id": "s-3" } }
                                },
                                {
                                    "when": { "event": "click", "object": "txt-1" },
                                    "action": { "action": "jump_to_slide", "target": { "scene": "sc-2" } }
                                },
                                {
                                    "when": { "event": "click", "object": "txt-1" },
                                    "action": { "action": "lightbox_slide", "slide": "s-4" }
                                },
                                {
                                    "when": { "event": "click", "object": "txt-1" },
                                    "action": { "action": "lightbox_slide", "slide": "s-2" }
                                }
                            ]
                        },
                        {
                            "id": "s-2",
                            "title": "Slide 2"
                        }
                    ]
                },
                {
                    "id": "sc-2",
                    "title": "Scene 2",
                    "slides": [
                        {
                            "id": "s-3",
                            "title": "Slide 3",
                            "question": {
                                "kind": "true_false",
                                "prompt": "True?",
                                "choices": [
                                    { "id": "t", "text": "True", "correct": true },
                                    { "id": "f", "text": "False", "correct": false }
                                ]
                            }
                        },
                        {
                            "id": "s-4",
                            "title": "Results",
                            "triggers": [
                                {
                                    "when": { "event": "timeline_starts" },
                                    "action": { "action": "submit_results" }
                                }
                            ]
                        }
                    ]
                }
            ]
        });
        let course: Course = serde_json::from_value(json).unwrap();
        let errs: Vec<_> = course
            .validate()
            .into_iter()
            .filter(|i| i.severity == Severity::Error)
            .collect();
        assert!(errs.is_empty(), "fixture should validate: {errs:#?}");
        course
    }

    fn assert_no_errors(course: &Course, context: &str) {
        let errs: Vec<_> = course
            .validate()
            .into_iter()
            .filter(|i| i.severity == Severity::Error)
            .collect();
        assert!(errs.is_empty(), "{context}: {errs:#?}");
    }

    fn assert_scene_one_scoped(course: &Course) {
        let scene_scoped = course
            .scoped_for_publish(&PublishScope::Scene("sc-1".into()))
            .unwrap();
        assert_eq!(scene_scoped.scenes.len(), 1);
        assert_eq!(scene_scoped.scenes[0].id, "sc-1");
        assert_eq!(scene_scoped.scenes[0].slides.len(), 2);
        assert_eq!(scene_scoped.start_slide, None);
        assert_eq!(scene_scoped.scenes[0].start_slide.as_deref(), Some("s-2"));
        assert_eq!(
            scene_scoped.tracking,
            TrackingSettings {
                slides_viewed: Some(SlidesViewedTracking::All),
                quiz: None,
            }
        );
        let s1 = &scene_scoped.scenes[0].slides[0];
        assert_eq!(s1.triggers.len(), 2);
        assert!(matches!(
            &s1.triggers[0].action,
            Action::JumpToSlide {
                target: SlideTarget::Id(id)
            } if id == "s-2"
        ));
        assert!(matches!(
            &s1.triggers[1].action,
            Action::LightboxSlide { slide } if slide == "s-2"
        ));
        if let ObjectKind::Text { runs, .. } = &s1.objects[0].kind {
            assert!(matches!(&runs[0].link, Some(Link::Slide { slide }) if slide == "s-2"));
            assert!(runs[1].link.is_none());
        } else {
            panic!("expected text object");
        }
        assert_no_errors(&scene_scoped, "scene scoped errors");
    }

    #[test]
    fn m90_t5_scoped_for_publish_scene_and_slide_validate_cleanly() {
        let course = multi_scene_course();

        let full = course
            .scoped_for_publish(&PublishScope::EntireCourse)
            .unwrap();
        assert_eq!(full, course);

        assert_scene_one_scoped(&course);

        let slide_scoped = course
            .scoped_for_publish(&PublishScope::Slide("s-1".into()))
            .unwrap();
        assert_eq!(slide_scoped.scenes.len(), 1);
        assert_eq!(slide_scoped.scenes[0].slides.len(), 1);
        assert_eq!(slide_scoped.scenes[0].slides[0].id, "s-1");
        assert_eq!(slide_scoped.scenes[0].start_slide, None);
        assert!(slide_scoped.scenes[0].slides[0].triggers.is_empty());
        assert_no_errors(&slide_scoped, "slide scoped errors");

        let quiz_scene = course
            .scoped_for_publish(&PublishScope::Scene("sc-2".into()))
            .unwrap();
        assert_eq!(
            quiz_scene.tracking.quiz,
            Some(QuizTracking {
                slide: Some("s-4".into())
            })
        );
        assert_no_errors(&quiz_scene, "quiz scene errors");
    }

    #[test]
    fn rel0190_f1_scoped_publish_keeps_only_kept_slide_comments() {
        use crate::{Comment, CommentStatus};

        fn comment(id: &str, slide_id: &str) -> Comment {
            Comment {
                id: id.to_owned(),
                reply_to: None,
                slide_id: slide_id.to_owned(),
                layer_id: None,
                x: None,
                y: None,
                time_ms: None,
                reviewer: String::new(),
                date: String::new(),
                text: "note".to_owned(),
                status: CommentStatus::Open,
                round: 1,
                source_course_id: String::new(),
                source_course_version: String::new(),
            }
        }

        let mut course = multi_scene_course();
        course.comments.push(comment("c1", "s-1"));
        course.comments.push(comment("c2", "s-2"));

        let slide_scoped = course
            .scoped_for_publish(&PublishScope::Slide("s-1".into()))
            .unwrap();
        let kept: Vec<&str> = slide_scoped
            .comments
            .iter()
            .map(|c| c.id.as_str())
            .collect();
        assert_eq!(kept, ["c1"], "only the kept slide's comment may remain");

        let scene_scoped = course
            .scoped_for_publish(&PublishScope::Scene("sc-1".into()))
            .unwrap();
        assert_eq!(scene_scoped.comments.len(), 2);
    }

    #[test]
    fn m90_t5_scoped_for_publish_missing_target_errors() {
        let course = multi_scene_course();
        assert!(
            course
                .scoped_for_publish(&PublishScope::Scene("missing-scene".into()))
                .is_err()
        );
        assert!(
            course
                .scoped_for_publish(&PublishScope::Slide("missing-slide".into()))
                .is_err()
        );
    }
}
