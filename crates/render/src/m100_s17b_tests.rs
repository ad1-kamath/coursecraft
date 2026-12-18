use std::sync::Arc;

use coursecraft_course::Course;
use coursecraft_logic::{Input, ObjectSample, Player};
use coursecraft_playback::NullBackend;
use coursecraft_playback::overlay_clip::{OverlayClip, compute_overlay_clip_transformed};
use egui::{Pos2, Rect, pos2, vec2};
use serde_json::json;

use crate::compose::{DrawItem, GroupAnim, Hit, Visual, compose, overlay_screen_geometry};
use crate::layout::SlideTransform;
use crate::media::{MediaCache, MediaFetch, MediaSource};
use crate::media_driver::MediaDriver;
use crate::mesh_post::MeshPost;
use crate::player_frame::PlayerFrame;
use crate::view::{SlideView, compute_slide_overlay_occlusions};

struct EmptyMedia;
impl MediaSource for EmptyMedia {
    fn get(&self, _src: &str) -> MediaFetch {
        MediaFetch::Missing
    }
}

fn course_from_value(v: serde_json::Value) -> Course {
    serde_json::from_value(v).expect("valid course json")
}

fn transform_corners_via_mesh_post(t: &SlideTransform, item: &DrawItem) -> [(f32, f32); 4] {
    let visual_rect = t.to_screen_rect(item.rect);
    let (sx, sy) = item.anim.scale;
    let screen_rect = Rect::from_center_size(
        visual_rect.center(),
        vec2(visual_rect.width() / sx, visual_rect.height() / sy),
    );
    let mut mesh = egui::Mesh::default();
    mesh.add_colored_rect(screen_rect, egui::Color32::WHITE);
    let post = MeshPost {
        centre: screen_rect.center(),
        scale: (sx, sy),
        rotation: item.rotation,
        flip_h: item.flip_h,
        flip_v: item.flip_v,
        offset: egui::Vec2::ZERO,
        mask: None,
        tint: None,
        opacity: 1.0,
    };
    let mut mesh = post.apply(mesh, 1.0);
    if let Some(ga) = &item.group_anim {
        let gframe = t.to_screen_rect(ga.frame);
        let group_post = MeshPost {
            centre: gframe.center(),
            scale: ga.sample.scale,
            rotation: ga.sample.rotation_deg,
            flip_h: false,
            flip_v: false,
            offset: vec2(
                ga.sample.offset.0 * t.scale(),
                ga.sample.offset.1 * t.scale(),
            ),
            mask: None,
            tint: None,
            opacity: 1.0,
        };
        mesh = group_post.apply(mesh, 1.0);
    }
    [
        (mesh.vertices[0].pos.x, mesh.vertices[0].pos.y),
        (mesh.vertices[1].pos.x, mesh.vertices[1].pos.y),
        (mesh.vertices[3].pos.x, mesh.vertices[3].pos.y),
        (mesh.vertices[2].pos.x, mesh.vertices[2].pos.y),
    ]
}

#[test]
fn m100_s17b_overlay_geometry_matches_group_anim_motion_path_lightbox_and_letterbox() {
    let course = course_from_value(json!({
        "schema_version": 1,
        "id": "m100-s17b-geom",
        "title": "Geom",
        "slide_size": { "w": 1280, "h": 720 },
        "start_slide": "s1",
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "objects": [
                    {
                        "id": "rotated_web",
                        "kind": { "type": "web", "source": { "type": "url", "url": "https://example.com" } },
                        "frame": { "x": 120.0, "y": 80.0, "w": 400.0, "h": 240.0 },
                        "rotation": 33.0
                    },
                    {
                        "id": "flipped_video",
                        "kind": { "type": "video", "src": "v.mp4" },
                        "frame": { "x": 200.0, "y": 140.0, "w": 320.0, "h": 180.0 },
                        "rotation": -18.0,
                        "flip_h": true
                    },
                    {
                        "id": "scale_and_motion_orient",
                        "kind": { "type": "web", "source": { "type": "url", "url": "https://example.com" } },
                        "frame": { "x": 300.0, "y": 200.0, "w": 200.0, "h": 120.0 },
                        "entrance": { "effect": { "type": "zoom" }, "duration_ms": 1000, "easing": "linear" },
                        "motion_paths": [{
                            "id": "mp1",
                            "start_ms": 0,
                            "points": [
                                { "x": 0.0, "y": 0.0 },
                                { "x": 100.0, "y": 0.0 },
                                { "x": 180.0, "y": 100.0 }
                            ],
                            "duration_ms": 1000,
                            "easing": "linear",
                            "relative": true,
                            "orient": true
                        }]
                    },
                    {
                        "id": "rotated_scaled_group_anim",
                        "kind": { "type": "web", "source": { "type": "url", "url": "https://example.com" } },
                        "frame": { "x": 250.0, "y": 150.0, "w": 240.0, "h": 160.0 },
                        "rotation": 15.0,
                        "flip_v": true
                    },
                    {
                        "id": "open_lb",
                        "kind": { "type": "button", "label": "Open" },
                        "frame": { "x": 20.0, "y": 20.0, "w": 80.0, "h": 32.0 }
                    }
                ],
                "triggers": [
                    { "when": { "event": "click", "object": "open_lb" }, "action": { "action": "lightbox_slide", "slide": "s_lb" } }
                ]
            },
            {
                "id": "s_lb",
                "title": "Lightbox",
                "objects": [
                    {
                        "id": "lb_rotated_web",
                        "kind": { "type": "web", "source": { "type": "url", "url": "https://example.com/lb" } },
                        "frame": { "x": 220.0, "y": 120.0, "w": 420.0, "h": 260.0 },
                        "rotation": 28.0,
                        "flip_h": true
                    }
                ]
            }]
        }]
    }));
    let mut player = Player::new(&course).expect("valid player");
    player.handle(&Input::Start);
    player.handle(&Input::Tick { ms: 700 });
    let mut items = compose(&player);
    let mut saw_motion_orient = false;
    for item in &mut items {
        match &item.hit {
            Hit::Object(id) if id == "scale_and_motion_orient" => {
                assert!(
                    item.anim.scale.0 < 0.99 && item.anim.scale.1 < 0.99,
                    "expected real zoom entrance scale < 1.0, got {:?}",
                    item.anim.scale
                );
                assert!(
                    item.rotation.abs() > 1.0,
                    "expected real orient motion-path rotation != 0, got {}",
                    item.rotation
                );
                saw_motion_orient = true;
            }
            Hit::Object(id) if id == "rotated_scaled_group_anim" => {
                item.group_anim = Some(Arc::new(GroupAnim {
                    id: "g1".to_owned(),
                    frame: Rect::from_min_size(pos2(200.0, 100.0), vec2(400.0, 300.0)),
                    sample: ObjectSample {
                        offset: (40.0, -25.0),
                        scale: (0.8, 0.9),
                        rotation_deg: 27.0,
                        opacity: 0.75,
                        ..ObjectSample::IDENTITY
                    },
                }));
            }
            _ => {}
        }
    }
    assert!(
        saw_motion_orient,
        "scale_and_motion_orient must be composed"
    );

    // Letterboxed non-16:9 viewport (e.g. 1000x800 for a 1280x720 slide)
    let t = SlideTransform::fit(
        Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0)),
        course.slide_size,
    )
    .expect("fit transform");

    let assert_corners_match = |tx: &SlideTransform, item: &DrawItem, label: &str| {
        let geom = overlay_screen_geometry(tx, item).expect(label);
        let expected = transform_corners_via_mesh_post(tx, item);
        let actual = [
            geom.transform.map_point(geom.rect, (0.0, 0.0)),
            geom.transform.map_point(geom.rect, (geom.rect[2], 0.0)),
            geom.transform
                .map_point(geom.rect, (geom.rect[2], geom.rect[3])),
            geom.transform.map_point(geom.rect, (0.0, geom.rect[3])),
        ];
        for (idx, (a, e)) in actual.iter().zip(expected.iter()).enumerate() {
            assert!(
                (a.0 - e.0).abs() < 1e-3 && (a.1 - e.1).abs() < 1e-3,
                "{label} corner {idx} mismatch: actual={a:?} vs expected={e:?}"
            );
        }
        geom
    };

    for item in &items {
        let Hit::Object(id) = &item.hit else {
            continue;
        };
        if id == "open_lb" {
            continue;
        }
        let geom = assert_corners_match(&t, item, id);
        if id == "rotated_scaled_group_anim" {
            assert!(
                (geom.opacity - 0.75).abs() < 1e-4,
                "group opacity should propagate: got {}",
                geom.opacity
            );
        }
    }

    // Lightbox transform in the same letterboxed viewport
    player.handle(&Input::Click {
        object: "open_lb".to_owned(),
    });
    assert!(player.lightbox_open(), "lightbox should open");
    let ctx = egui::Context::default();
    let mut frame = PlayerFrame::new();
    let mut view = SlideView::new();
    let mut media = MediaCache::default();
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0))),
        time: Some(0.5),
        ..Default::default()
    };
    let mut full = ctx.run_ui(raw, |ui| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let _ = frame.show(ui, &player, &mut view, Some((&mut media, &EmptyMedia)));
            });
    });
    full.textures_delta.clear();
    let lb_t = view.lightbox_transform().expect("lightbox transform");
    let lb_items = compose(&player);
    let lb_item = lb_items
        .iter()
        .find(|it| matches!(&it.hit, Hit::Object(id) if id == "lb_rotated_web"))
        .expect("lb_rotated_web composed");
    assert_corners_match(&lb_t, lb_item, "lb_rotated_web");
}

#[test]
fn m100_s17b_media_driver_and_occlusion_handle_rotated_video_corners() {
    // Occluder placed at (235, 10), outside v_rot's unrotated rect [100,100,300,100],
    // but overlapping its 45° rotated top corner.
    let course = course_from_value(json!({
        "schema_version": 1,
        "id": "m100-s17b-occ",
        "title": "Rotated Occ",
        "slide_size": { "w": 1280, "h": 720 },
        "start_slide": "s1",
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "objects": [
                    {
                        "id": "v_rot",
                        "kind": { "type": "video", "src": "v1.mp4" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 300.0, "h": 100.0 },
                        "rotation": 45.0,
                        "flip_h": true,
                        "entrance": { "effect": { "type": "fade" }, "duration_ms": 1000, "easing": "linear" }
                    },
                    {
                        "id": "v_plain",
                        "kind": { "type": "video", "src": "v2.mp4" },
                        "frame": { "x": 500.0, "y": 100.0, "w": 200.0, "h": 100.0 }
                    },
                    {
                        "id": "w_rot",
                        "kind": { "type": "web", "source": { "type": "url", "url": "https://example.com" } },
                        "frame": { "x": 100.0, "y": 100.0, "w": 300.0, "h": 100.0 },
                        "rotation": 45.0
                    },
                    {
                        "id": "occ",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                        "frame": { "x": 235.0, "y": 10.0, "w": 30.0, "h": 30.0 }
                    }
                ]
            }]
        }]
    }));
    let mut player = Player::new(&course).expect("valid player");
    player.handle(&Input::Start);
    player.handle(&Input::Tick { ms: 500 });

    let ctx = egui::Context::default();
    let mut frame = PlayerFrame::new();
    let mut view = SlideView::new();
    let mut media = MediaCache::default();
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))),
        time: Some(0.0),
        ..Default::default()
    };
    let mut full = ctx.run_ui(raw, |ui| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let _ = frame.show(ui, &player, &mut view, Some((&mut media, &EmptyMedia)));
            });
    });
    full.textures_delta.clear();

    let backend = NullBackend::new();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
    driver.layout_videos_with_cutouts(&player, &view, false, &[]);

    let rot_clip = backend.last_video_clip("v_rot").expect("v_rot recorded");
    assert!(!rot_clip.transform.is_identity());
    assert!(rot_clip.transform.css_transform().is_some());
    assert!(
        rot_clip.opacity > 0.0 && rot_clip.opacity < 1.0,
        "animated video opacity must be forwarded mid-fade, got {}",
        rot_clip.opacity
    );
    assert!(
        !rot_clip.cutouts.is_empty(),
        "occluder overlapping rotated corner must be included"
    );

    let plain_clip = backend
        .last_video_clip("v_plain")
        .expect("v_plain recorded");
    assert!(plain_clip.transform.is_identity());
    assert_eq!(plain_clip.transform.css_transform(), None);
    assert!(
        (plain_clip.opacity - 1.0).abs() < 1e-4,
        "unanimated video opacity must be 1.0, got {}",
        plain_clip.opacity
    );

    let items = compose(&player);
    let composed_v_rot = items
        .iter()
        .find(|it| matches!(&it.hit, Hit::Object(id) if id == "v_rot"))
        .expect("v_rot composed");
    assert!(
        (rot_clip.opacity - composed_v_rot.opacity).abs() < 1e-4,
        "recorded opacity {} must match composed opacity {}",
        rot_clip.opacity,
        composed_v_rot.opacity
    );
    assert!(
        items
            .iter()
            .any(|it| matches!(it.visual, Visual::Web { .. }))
    );
    let t = SlideTransform::fit(
        Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0)),
        course.slide_size,
    )
    .expect("fit transform");
    let occ_map = compute_slide_overlay_occlusions(&t, &items, None);
    let w_occ = occ_map.get("w_rot").expect("w_rot occlusion");
    assert_eq!(w_occ.cutouts.len(), 1);
}

#[test]
fn m100_s17b_unrotated_video_in_translating_group_with_wipe_clip() {
    let course = course_from_value(json!({
        "schema_version": 1,
        "id": "m100-s17b-group-wipe",
        "title": "Group Wipe",
        "slide_size": { "w": 1280, "h": 720 },
        "start_slide": "s1",
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "groups": [{
                    "id": "g1",
                    "entrance": { "effect": { "type": "fly_in", "from": "left" }, "duration_ms": 1000, "easing": "linear" }
                }],
                "objects": [{
                    "id": "v_grp_wipe",
                    "group": "g1",
                    "kind": { "type": "video", "src": "v.mp4" },
                    "frame": { "x": 600.0, "y": 200.0, "w": 200.0, "h": 160.0 },
                    "entrance": { "effect": { "type": "wipe", "from": "left" }, "duration_ms": 1000, "easing": "linear" }
                }]
            }]
        }]
    }));
    let mut player = Player::new(&course).expect("valid player");
    player.handle(&Input::Start);
    player.handle(&Input::Tick { ms: 500 });

    let items = compose(&player);
    let item = items
        .iter()
        .find(|it| matches!(&it.hit, Hit::Object(id) if id == "v_grp_wipe"))
        .expect("v_grp_wipe composed");
    let ga = item.group_anim.as_ref().expect("active group_anim");
    assert!(
        ga.sample.offset.0.abs() > 100.0,
        "expected translating group offset, got {:?}",
        ga.sample.offset
    );
    assert_eq!(ga.sample.scale, (1.0, 1.0));
    assert_eq!(ga.sample.rotation_deg, 0.0);
    assert!(item.clip.is_some(), "expected active wipe clip");

    let ctx = egui::Context::default();
    let mut frame = PlayerFrame::new();
    let mut view = SlideView::new();
    let mut media = MediaCache::default();
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))),
        time: Some(0.5),
        ..Default::default()
    };
    let mut full = ctx.run_ui(raw, |ui| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let _ = frame.show(ui, &player, &mut view, Some((&mut media, &EmptyMedia)));
            });
    });
    full.textures_delta.clear();

    let backend = NullBackend::new();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
    driver.layout_videos_with_cutouts(&player, &view, false, &[]);

    let rec = backend
        .last_video_clip("v_grp_wipe")
        .expect("v_grp_wipe recorded");
    assert!(rec.transform.is_identity());
    assert!(
        rec.local_clip.is_some(),
        "grouped unrotated wipe must preserve local_clip instead of pre-translation visible_clip"
    );
    let slide_rect = view.last_transform().expect("slide transform").slide_rect();
    let expected_vis = [
        slide_rect.min.x,
        slide_rect.min.y,
        slide_rect.width(),
        slide_rect.height(),
    ];
    let recorded_vis = rec.visible_clip.expect("visible_clip");
    for (a, b) in recorded_vis.iter().zip(expected_vis.iter()) {
        assert!(
            (a - b).abs() < 1e-3,
            "visible_clip {recorded_vis:?} must match slide rect {expected_vis:?}"
        );
    }

    let clip = compute_overlay_clip_transformed(
        rec.rect.expect("rect"),
        rec.transform,
        rec.local_clip,
        rec.visible_clip,
        &rec.cutouts,
        true,
    );
    let OverlayClip::Cutout(css) = clip else {
        panic!("expected Cutout for shifted wipe region, got {clip:?}");
    };
    assert!(
        css.contains("M0.0 0.0"),
        "shifted wipe clip should start at local origin: {css}"
    );
}
