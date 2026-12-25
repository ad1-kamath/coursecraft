//! M110 s10: theme packs and slide designs over the control channel.

use std::path::{Path, PathBuf};

use coursecraft_engine::Session;
use serde_json::{Value, json};

use crate::dispatch::{CODE_ENGINE_ERROR, CODE_FORBIDDEN, CODE_INVALID_PARAMS};
use crate::{HeadlessHost, dispatch, read_pack};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("m110-s10-control-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

fn host(dir: &Path) -> HeadlessHost {
    HeadlessHost::new(Session::new_course("Tidy benches"), None)
        .with_allowed_roots(vec![dir.to_path_buf()])
}

fn call(host: &mut HeadlessHost, method: &str, params: Value) -> Value {
    dispatch(
        host,
        &json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}),
        "",
    )
}

fn fonts_saved(path: &Path) -> bool {
    let project = coursecraft_format::open_ccraft_file(path).expect("open");
    !project.course.fonts.is_empty()
        && project
            .course
            .fonts
            .iter()
            .all(|f| project.media.iter().any(|(name, _)| *name == f.src))
}

#[test]
fn m110_s10_a_built_in_pack_applied_over_the_channel_is_saved_with_its_fonts() {
    let dir = scratch("apply");
    for (method, params) in [
        (
            "command.run",
            json!({"id": "theme.apply_pack", "params": {"pack": "builtin:harbour"}}),
        ),
        (
            "command.batch",
            json!({"steps": [
                {"id": "theme.apply_pack", "params": {"pack": "builtin:harbour"}},
                {"id": "slide.set_design",
                 "params": {"slides": ["slide1"], "design": "builtin:text-panel"}}
            ]}),
        ),
    ] {
        let mut host = host(&dir);
        let reply = call(&mut host, method, params);
        assert!(reply.get("error").is_none(), "{reply}");
        let path = dir.join(format!("{method}.ccraft"));
        let reply = call(&mut host, "file.save", json!({ "path": path }));
        assert!(reply.get("error").is_none(), "{reply}");
        assert!(fonts_saved(&path), "{method}");
    }
}

#[test]
fn m110_s10_a_preview_over_the_channel_changes_nothing() {
    let dir = scratch("preview");
    let mut host = host(&dir);
    let before = host.session.course.clone();
    let reply = call(
        &mut host,
        "command.run",
        json!({"id": "theme.pack_preview", "params": {"pack": "builtin:harbour"}}),
    );
    assert_eq!(reply["result"]["changed"], true, "{reply}");
    assert_eq!(host.session.course, before);
    assert!(host.media_source.snapshot_in_memory().is_empty());
}

#[test]
fn m110_s10_hostile_pack_arguments_are_refused() {
    let dir = scratch("bad");
    let mut host = host(&dir);
    let junk = dir.join("junk.cctheme");
    std::fs::write(&junk, b"junk").expect("write");
    let before = host.session.course.clone();
    for params in [
        json!({"pack": 3}),
        json!({"pack": "builtin:nothing"}),
        json!({"pack": "/etc/hosts"}),
        json!({ "pack": junk }),
        json!({"pack": "builtin:harbour", "colors_only": "yes"}),
        json!({"pack": "builtin:harbour", "course": {}}),
        json!({"pack": "builtin:harbour", "colors_only": true, "designs": true}),
    ] {
        let reply = call(
            &mut host,
            "command.run",
            json!({"id": "theme.apply_pack", "params": params}),
        );
        assert_eq!(reply["error"]["code"], CODE_INVALID_PARAMS, "{reply}");
    }
    assert_eq!(host.session.course, before);
}

#[test]
fn m110_s10_a_pack_is_saved_only_inside_the_write_folders() {
    let dir = scratch("save");
    let inside = dir.join("inside");
    std::fs::create_dir_all(&inside).expect("dir");
    let mut host = host(&inside);

    let outside = dir.join("look.cctheme");
    let reply = call(&mut host, "pack.save", json!({ "path": outside }));
    assert_eq!(reply["error"]["code"], CODE_FORBIDDEN, "{reply}");
    let climbing = inside.join("..").join("look.cctheme");
    let reply = call(&mut host, "pack.save", json!({ "path": climbing }));
    assert_eq!(reply["error"]["code"], CODE_FORBIDDEN, "{reply}");
    assert!(!outside.exists());

    let reply = call(&mut host, "pack.save", json!({}));
    assert_eq!(reply["error"]["code"], CODE_INVALID_PARAMS, "{reply}");
    let course_name = inside.join("look.ccraft");
    let reply = call(&mut host, "pack.save", json!({ "path": course_name }));
    assert_eq!(reply["error"]["code"], CODE_ENGINE_ERROR, "{reply}");
    assert!(!course_name.exists());

    let path = inside.join("look.cctheme");
    let reply = call(
        &mut host,
        "pack.save",
        json!({"path": path, "name": "Bench look"}),
    );
    assert_eq!(reply["result"]["name"], "Bench look", "{reply}");
    let pack = read_pack(path.to_str().expect("utf8")).expect("opens");
    assert_eq!(pack.description.name, "Bench look");
}
