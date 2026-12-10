//! M69 S2: save prunes unreferenced media, and control writes stay in the allowed folders.

use std::path::{Path, PathBuf};

use coursecraft_engine::Session;
use serde_json::json;

use crate::dispatch::check_write_path;
use crate::{ControlHost, HeadlessHost, dispatch};

fn scratch(sub: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("coursecraft-m69-s2").join(sub);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch");
    dir
}

fn add_object(host: &mut HeadlessHost, kind: serde_json::Value) -> String {
    let slide = host.session.course.scenes[0].slides[0].id.clone();
    let result = host
        .run(
            "object.add",
            &json!({
                "slide": slide,
                "kind": kind,
                "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 100.0 }
            }),
        )
        .expect("object.add");
    result["id"].as_str().expect("object id").to_owned()
}

fn media_names(path: &Path) -> Vec<String> {
    let bytes = std::fs::read(path).expect("read saved file");
    let mut names: Vec<String> = coursecraft_format::open_project(&bytes)
        .expect("open saved file")
        .media
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    names.sort();
    names
}

#[test]
fn save_prunes_unreferenced_media_and_undo_still_restores_it() {
    let dir = scratch("prune");
    let mut host = HeadlessHost::new(Session::blank("Prune"), None);
    host.session.course.player.logo = Some("logo.png".to_owned());
    let hero = add_object(&mut host, json!({ "type": "image", "src": "hero.png" }));
    add_object(
        &mut host,
        json!({ "type": "web", "source": { "type": "folder", "path": "web/site", "entry": "index.html" } }),
    );
    host.media_source.set_in_memory(&[
        ("hero.png".to_owned(), b"H".to_vec()),
        ("logo.png".to_owned(), b"L".to_vec()),
        ("junk.png".to_owned(), b"J".to_vec()),
        ("web/site/index.html".to_owned(), b"<p>".to_vec()),
        ("web/site/app.js".to_owned(), b"//".to_vec()),
        ("web/other/index.html".to_owned(), b"<p>".to_vec()),
    ]);

    let first = dir.join("first.ccraft");
    host.save(Some(&first)).expect("save");
    assert_eq!(
        media_names(&first),
        [
            "hero.png",
            "logo.png",
            "web/site/app.js",
            "web/site/index.html"
        ]
    );

    // Delete the object, save again, then undo: its picture must come back.
    let slide = host.session.course.scenes[0].slides[0].id.clone();
    host.run("object.delete", &json!({ "slide": slide, "object": hero }))
        .expect("delete");
    let second = dir.join("second.ccraft");
    host.save(Some(&second)).expect("save again");
    assert_eq!(
        media_names(&second),
        ["logo.png", "web/site/app.js", "web/site/index.html"]
    );
    host.undo().expect("undo");
    let third = dir.join("third.ccraft");
    host.save(Some(&third)).expect("save after undo");
    assert!(media_names(&third).contains(&"hero.png".to_owned()));
}

#[test]
fn save_reads_referenced_media_from_the_media_folder_on_disk() {
    let dir = scratch("disk");
    std::fs::create_dir_all(dir.join("media").join("web").join("site")).expect("dirs");
    std::fs::write(dir.join("media").join("hero.png"), b"H").expect("hero");
    std::fs::write(dir.join("media").join("junk.png"), b"J").expect("junk");
    std::fs::write(dir.join("media/web/site/index.html"), b"<p>").expect("web");
    let mut host = HeadlessHost::new(Session::blank("Disk"), Some(dir.join("course.json")));
    add_object(&mut host, json!({ "type": "image", "src": "hero.png" }));
    add_object(
        &mut host,
        json!({ "type": "web", "source": { "type": "folder", "path": "web/site", "entry": "index.html" } }),
    );
    let out = dir.join("out.ccraft");
    host.save(Some(&out)).expect("save");
    assert_eq!(media_names(&out), ["hero.png", "web/site/index.html"]);
}

fn save_request(path: &Path) -> serde_json::Value {
    json!({ "jsonrpc": "2.0", "id": 1, "method": "file.save",
        "params": { "token": "t", "path": path.to_string_lossy() } })
}

#[test]
fn file_save_and_render_slide_refuse_paths_outside_the_allowed_roots() {
    let root = scratch("roots");
    let allowed = root.join("allowed");
    let outside = root.join("outside");
    std::fs::create_dir_all(&allowed).expect("allowed");
    std::fs::create_dir_all(&outside).expect("outside");
    let mut host =
        HeadlessHost::new(Session::blank("Roots"), None).with_allowed_roots(vec![allowed.clone()]);

    let denied = dispatch(&mut host, &save_request(&outside.join("x.ccraft")), "t");
    assert_eq!(denied["error"]["code"], crate::dispatch::CODE_FORBIDDEN);
    assert!(!outside.join("x.ccraft").exists());
    let ok = dispatch(&mut host, &save_request(&allowed.join("x.ccraft")), "t");
    assert!(ok.get("result").is_some(), "{ok}");

    let slide = host.session.course.scenes[0].slides[0].id.clone();
    let render = |path: &Path, host: &mut HeadlessHost| {
        dispatch(
            host,
            &json!({ "jsonrpc": "2.0", "id": 2, "method": "render.slide",
                "params": { "token": "t", "slide": slide, "path": path.to_string_lossy() } }),
            "t",
        )
    };
    let denied = render(&outside.join("s.png"), &mut host);
    assert_eq!(denied["error"]["code"], crate::dispatch::CODE_FORBIDDEN);
    assert!(!outside.join("s.png").exists());
    let ok = render(&allowed.join("s.png"), &mut host);
    assert!(ok.get("result").is_some(), "{ok}");
    assert!(allowed.join("s.png").is_file());
}

#[test]
fn check_write_path_rejects_traversal_empty_and_null_paths() {
    let root = scratch("check");
    let roots = vec![root.clone()];
    assert!(check_write_path(&root.join("a").join("b.png"), &roots).is_ok());
    assert!(check_write_path(&root.join("a").join("..").join("b.png"), &roots).is_err());
    assert!(check_write_path(Path::new(""), &roots).is_err());
    assert!(check_write_path(Path::new("a\0b"), &roots).is_err());
    assert!(check_write_path(&root.join("b.png"), &[]).is_err());
}

#[test]
fn check_write_path_rejects_a_link_that_leaves_the_root() {
    let root = scratch("link");
    let allowed = root.join("allowed");
    let outside = root.join("outside");
    std::fs::create_dir_all(&allowed).expect("allowed");
    std::fs::create_dir_all(&outside).expect("outside");
    let link = allowed.join("escape");
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(&outside, &link).is_ok();
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_dir(&outside, &link).is_ok();
    if !made {
        eprintln!("skipped: this OS refused to create a directory link");
        return;
    }
    let roots = vec![allowed];
    assert!(check_write_path(&link.join("x.png"), &roots).is_err());
}

#[test]
fn m89_t3_app_write_roots_leave_out_the_current_folder() {
    let project = scratch("m89-roots").join("course");
    std::fs::create_dir_all(&project).expect("project");
    let data = scratch("m89-roots-data");
    let roots = crate::scoped_write_roots(Some(&project), Some(&data));
    assert!(roots.contains(&project));
    assert!(roots.contains(&data));
    assert!(roots.contains(&std::env::temp_dir()));
    let cwd = std::env::current_dir().expect("cwd");
    assert!(
        !roots.contains(&cwd),
        "the working folder is not a root: {roots:?}"
    );
    // The headless default (CLI and MCP processes) still has it.
    assert!(crate::default_write_roots(Some(&project)).contains(&cwd));
}

#[test]
fn m89_fix_a_bare_project_file_name_keeps_its_own_folder_as_a_root() {
    let data = scratch("m89-bare-data");
    let project = std::path::Path::new("deck.ccraft");
    let roots = crate::scoped_write_roots(Some(project), Some(&data));
    assert!(
        check_write_path(std::path::Path::new("deck.ccraft"), &roots).is_ok(),
        "{roots:?}"
    );
    assert!(check_write_path(std::path::Path::new("shot.png"), &roots).is_ok());
    let elsewhere = std::env::current_dir()
        .expect("cwd")
        .ancestors()
        .last()
        .expect("a root")
        .join("coursecraft-m89-outside.png");
    assert!(check_write_path(&elsewhere, &roots).is_err());
    // Without a project there is still no working-folder root.
    let none = crate::scoped_write_roots(None, Some(&data));
    assert!(!none.contains(&std::env::current_dir().expect("cwd")));
}
