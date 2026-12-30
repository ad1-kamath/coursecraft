//! Tests for coursecraft-control.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;

use coursecraft_engine::Session;
use serde_json::json;

use crate::{ControlClient, ControlHost, ControlServer, HeadlessHost, dispatch};

fn scratch_dir(sub: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/agy-scratch")
        .join(sub);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    // No `..` in the path: the control channel refuses it for writes.
    std::fs::canonicalize(&dir).unwrap_or(dir)
}

#[test]
fn test_token_required() {
    let mut host = HeadlessHost::new(Session::blank("Test Token"), None);
    let token = "secret123";

    // Missing token
    let req_missing = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "session.info",
        "params": {}
    });
    let res = dispatch(&mut host, &req_missing, token);
    assert_eq!(res["error"]["code"], -32001);
    assert_eq!(res["error"]["message"], "unauthorized");

    // Wrong token
    let req_wrong = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "session.info",
        "params": { "token": "wrong" }
    });
    let res = dispatch(&mut host, &req_wrong, token);
    assert_eq!(res["error"]["code"], -32001);

    // Correct token
    let req_ok = json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "session.info",
        "params": { "token": "secret123" }
    });
    let res = dispatch(&mut host, &req_ok, token);
    assert!(res.get("result").is_some());
    assert_eq!(res["result"]["title"], "Test Token");
}

#[test]
fn test_dispatch_table_all_methods_on_headless_host() {
    let scratch = scratch_dir("control-dispatch-methods");
    let file_path = scratch.join("course.ccraft");

    let mut host = HeadlessHost::new(
        Session::blank("Full Dispatch Test"),
        Some(file_path.clone()),
    );
    let token = "test_tok";

    // 1. commands.list
    let res = dispatch(
        &mut host,
        &json!({ "jsonrpc": "2.0", "id": 1, "method": "commands.list", "params": { "token": token } }),
        token,
    );
    let cmds = res["result"].as_array().expect("array of commands");
    assert!(!cmds.is_empty());
    assert!(cmds.iter().any(|c| c["id"] == "slide.add"));

    // 2. command.run
    let res = dispatch(
        &mut host,
        &json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "command.run",
            "params": { "token": token, "id": "slide.add", "params": { "title": "Second Slide" } }
        }),
        token,
    );
    let new_slide_id = res["result"]["id"].as_str().expect("slide id").to_string();

    // 3. course.get (whole course & pointer)
    let res = dispatch(
        &mut host,
        &json!({ "jsonrpc": "2.0", "id": 3, "method": "course.get", "params": { "token": token } }),
        token,
    );
    assert_eq!(res["result"]["title"], "Full Dispatch Test");

    let res = dispatch(
        &mut host,
        &json!({ "jsonrpc": "2.0", "id": 4, "method": "course.get", "params": { "token": token, "pointer": "/title" } }),
        token,
    );
    assert_eq!(res["result"], "Full Dispatch Test");

    let res = dispatch(
        &mut host,
        &json!({ "jsonrpc": "2.0", "id": 5, "method": "course.get", "params": { "token": token, "pointer": "/nonexistent/field" } }),
        token,
    );
    assert_eq!(res["error"]["code"], -32004);

    // 4. course.validate
    let res = dispatch(
        &mut host,
        &json!({ "jsonrpc": "2.0", "id": 6, "method": "course.validate", "params": { "token": token } }),
        token,
    );
    assert!(res["result"].as_array().is_some());

    // 5. selection.get & selection.set
    let res = dispatch(
        &mut host,
        &json!({ "jsonrpc": "2.0", "id": 7, "method": "selection.get", "params": { "token": token } }),
        token,
    );
    assert_eq!(res["result"]["slide"], new_slide_id);

    let res = dispatch(
        &mut host,
        &json!({ "jsonrpc": "2.0", "id": 8, "method": "selection.set", "params": { "token": token, "slide": "slide1" } }),
        token,
    );
    assert_eq!(res["result"]["slide"], "slide1");

    let res = dispatch(
        &mut host,
        &json!({ "jsonrpc": "2.0", "id": 9, "method": "selection.set", "params": { "token": token, "slide": "ghost_slide" } }),
        token,
    );
    assert_eq!(res["error"]["code"], -32004);

    // 6. preview.run_inputs
    let res = dispatch(
        &mut host,
        &json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "preview.run_inputs",
            "params": {
                "token": token,
                "inputs": [{ "input": "start" }]
            }
        }),
        token,
    );
    assert!(res["result"]["effects"].as_array().is_some());

    // 7. session.info
    let res = dispatch(
        &mut host,
        &json!({ "jsonrpc": "2.0", "id": 11, "method": "session.info", "params": { "token": token } }),
        token,
    );
    assert_eq!(res["result"]["title"], "Full Dispatch Test");
    assert_eq!(res["result"]["dirty"], true);
    assert_eq!(res["result"]["can_undo"], true);

    // 8. edit.undo & edit.redo
    let res = dispatch(
        &mut host,
        &json!({ "jsonrpc": "2.0", "id": 12, "method": "edit.undo", "params": { "token": token } }),
        token,
    );
    assert!(res["result"]["revision"].is_number());

    let res = dispatch(
        &mut host,
        &json!({ "jsonrpc": "2.0", "id": 13, "method": "edit.redo", "params": { "token": token } }),
        token,
    );
    assert!(res["result"]["revision"].is_number());

    // 9. file.save & file.open
    let res = dispatch(
        &mut host,
        &json!({ "jsonrpc": "2.0", "id": 14, "method": "file.save", "params": { "token": token } }),
        token,
    );
    assert_eq!(
        res["result"]["path"],
        file_path.to_string_lossy().to_string()
    );
    assert!(file_path.exists());

    // Modify to make dirty
    let _ = host.run("course.set_title", &json!({ "title": "Dirty Title" }));
    assert!(host.info().dirty);

    // file.open without force fails with -32002
    let res = dispatch(
        &mut host,
        &json!({ "jsonrpc": "2.0", "id": 15, "method": "file.open", "params": { "token": token, "path": file_path.to_string_lossy().to_string() } }),
        token,
    );
    assert_eq!(res["error"]["code"], -32002);

    // file.open with force succeeds
    let res = dispatch(
        &mut host,
        &json!({ "jsonrpc": "2.0", "id": 16, "method": "file.open", "params": { "token": token, "path": file_path.to_string_lossy().to_string(), "force": true } }),
        token,
    );
    assert_eq!(res["result"]["title"], "Full Dispatch Test");
}

#[test]
fn test_batch_atomicity_through_command_batch() {
    let mut host = HeadlessHost::new(Session::blank("Batch Protocol"), None);
    let token = "tok";
    let initial_course = host.course().clone();

    // 1. Successful batch -> 1 undo step
    let res = dispatch(
        &mut host,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "command.batch",
            "params": {
                "token": token,
                "steps": [
                    { "id": "slide.add", "params": { "title": "Slide B" } },
                    { "id": "slide.add", "params": { "title": "Slide C" } }
                ]
            }
        }),
        token,
    );
    assert!(res["result"].as_array().is_some());
    assert_eq!(res["result"].as_array().unwrap().len(), 2);
    assert_eq!(host.info().revision, 1);

    // Undo reverts the whole batch in one step
    let res_undo = dispatch(
        &mut host,
        &json!({ "jsonrpc": "2.0", "id": 2, "method": "edit.undo", "params": { "token": token } }),
        token,
    );
    assert!(res_undo["result"].is_object());
    assert_eq!(host.course(), &initial_course);

    // 2. Failing batch -> rolls back, leaves byte-identical
    let before_fail = host.course().clone();
    let res_fail = dispatch(
        &mut host,
        &json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "command.batch",
            "params": {
                "token": token,
                "steps": [
                    { "id": "slide.add", "params": { "title": "Slide X" } },
                    { "id": "trigger.add", "params": { "slide": "slide1", "trigger": { "action": { "action": "show_layer", "layer": "ghost" }, "when": { "event": "submit" } } } }
                ]
            }
        }),
        token,
    );
    assert_eq!(res_fail["error"]["code"], -32000);
    assert_eq!(host.course(), &before_fail);
}

#[test]
fn test_real_round_trip_ephemeral_port() {
    let scratch = scratch_dir("real-round-trip");
    let server = ControlServer::start(Some(&scratch)).expect("start server");
    let bound_port = server.port();

    // Assert bound address is loopback
    assert!(bound_port > 0);

    let mut client = ControlClient::connect_from_config(&scratch).expect("connect client");

    let client_thread = std::thread::spawn(move || {
        let res_info = client
            .call("session.info", json!({}))
            .expect("session.info");
        assert_eq!(res_info["title"], "Round Trip Course");

        let res_cmd = client
            .call(
                "command.run",
                json!({ "id": "slide.add", "params": { "title": "Added Slide" } }),
            )
            .expect("command.run");
        assert!(res_cmd.get("id").is_some());

        let res_list = client
            .call("commands.list", json!({}))
            .expect("commands.list");
        assert!(!res_list.as_array().unwrap().is_empty());
    });

    let mut host = HeadlessHost::new(Session::blank("Round Trip Course"), None);
    let mut total_polled = 0;
    while total_polled < 3 {
        let n = server.poll(&mut host);
        total_polled += n;
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    client_thread.join().expect("client thread finished");

    // Check discovery file exists while running
    let disc_path = scratch.join("control.json");
    assert!(disc_path.exists());

    // Drop server and verify discovery file removed
    drop(server);
    assert!(!disc_path.exists());
}

#[test]
fn test_oversized_line_error() {
    let server = ControlServer::start(None).expect("start server");
    let port = server.port();

    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");

    // Write just over 16 MiB (16 MiB + 2 bytes) so the server drains the
    // socket before closing and never resets the connection with unread data.
    let chunk = vec![b'x'; 1024 * 1024]; // 1 MiB
    for _ in 0..16 {
        stream.write_all(&chunk).expect("write 1 MiB chunk");
    }
    let _ = stream.write_all(b"x\n");
    let _ = stream.flush();
    let _ = stream.shutdown(std::net::Shutdown::Write);

    // Server should send an error and close the connection
    let mut resp = String::new();
    let _ = stream.read_to_string(&mut resp);
    assert!(
        resp.contains("-32700"),
        "expected -32700 parse error, got {resp:?}"
    );
}

#[test]
fn test_never_binds_non_loopback() {
    let server = ControlServer::start(None).expect("start server");
    assert!(server.port() > 0);
    assert!(server.local_addr().ip().is_loopback());
    assert_eq!(
        server.local_addr().ip(),
        std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)
    );
    // Connect directly to 127.0.0.1 to assert loopback binding works
    let stream = TcpStream::connect(("127.0.0.1", server.port()));
    assert!(stream.is_ok());
}

#[test]
fn test_waker_fires_so_an_idle_owner_answers() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let scratch = scratch_dir("waker");
    let wakes = Arc::new(AtomicUsize::new(0));
    let wakes_in = Arc::clone(&wakes);
    let server = ControlServer::start_with_waker(
        Some(&scratch),
        Some(Arc::new(move || {
            wakes_in.fetch_add(1, Ordering::SeqCst);
        })),
    )
    .expect("start server");
    let mut client = ControlClient::connect_from_config(&scratch).expect("connect client");
    let client_thread = std::thread::spawn(move || client.call("session.info", json!({})));

    // The owner only polls after being woken, like an idle egui app.
    let mut host = HeadlessHost::new(Session::blank("Idle"), None);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while wakes.load(Ordering::SeqCst) == 0 {
        assert!(std::time::Instant::now() < deadline, "waker never fired");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(server.poll(&mut host), 1);
    let info = client_thread.join().expect("join").expect("session.info");
    assert_eq!(info["title"], "Idle");
}

#[test]
fn test_base64_known_vectors() {
    use crate::encode_base64;

    assert_eq!(encode_base64(b""), "");
    assert_eq!(encode_base64(b"f"), "Zg==");
    assert_eq!(encode_base64(b"fo"), "Zm8=");
    assert_eq!(encode_base64(b"foo"), "Zm9v");
    assert_eq!(encode_base64(b"foob"), "Zm9vYg==");
    assert_eq!(encode_base64(b"fooba"), "Zm9vYmE=");
    assert_eq!(encode_base64(b"foobar"), "Zm9vYmFy");
}

#[test]
fn m55a_r04_control_base64_matches_standard() {
    use crate::encode_base64;

    for (input, expected) in [
        (b"".as_slice(), ""),
        (b"f", "Zg=="),
        (b"fo", "Zm8="),
        (b"foo", "Zm9v"),
        (b"foob", "Zm9vYg=="),
        (b"fooba", "Zm9vYmE="),
        (b"foobar", "Zm9vYmFy"),
    ] {
        assert_eq!(encode_base64(input), expected);
    }
    let all_bytes: Vec<u8> = (0u8..=255).collect();
    let expected_all_bytes = concat!(
        "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8gISIjJCUmJygpKissLS4v",
        "MDEyMzQ1Njc4OTo7PD0+P0BBQkNERUZHSElKS0xNTk9QUVJTVFVWV1hZWltcXV5f",
        "YGFiY2RlZmdoaWprbG1ub3BxcnN0dXZ3eHl6e3x9fn+AgYKDhIWGh4iJiouMjY6P",
        "kJGSk5SVlpeYmZqbnJ2en6ChoqOkpaanqKmqq6ytrq+wsbKztLW2t7i5uru8vb6/",
        "wMHCw8TFxsfIycrLzM3Oz9DR0tPU1dbX2Nna29zd3t/g4eLj5OXm5+jp6uvs7e7v",
        "8PHy8/T19vf4+fr7/P3+/w==",
    );
    assert_eq!(encode_base64(&all_bytes), expected_all_bytes);
}

#[test]
fn test_render_slide_dispatch_and_file_output() {
    let scratch = scratch_dir("render-slide-test");
    let mut host = HeadlessHost::new(Session::blank("Render Test Course"), None)
        .with_allowed_roots(vec![scratch.clone()]);
    let token = "tok123";

    // 1. Missing slide returns error
    let req_missing = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "render.slide",
        "params": { "token": token, "slide": "nonexistent" }
    });
    let res_missing = dispatch(&mut host, &req_missing, token);
    assert_eq!(res_missing["error"]["code"], -32004);

    // 2. Width > 4096 is refused
    let req_wide = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "render.slide",
        "params": { "token": token, "width": 5000 }
    });
    let res_wide = dispatch(&mut host, &req_wide, token);
    assert_eq!(res_wide["error"]["code"], -32602);

    // 3. Render slide returns base64
    let req_render = json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "render.slide",
        "params": { "token": token, "width": 640 }
    });
    let res_render = dispatch(&mut host, &req_render, token);
    assert!(res_render.get("result").is_some());
    assert_eq!(res_render["result"]["width"], 640);
    assert_eq!(res_render["result"]["height"], 360);
    let b64 = res_render["result"]["png_base64"]
        .as_str()
        .expect("png_base64 string");
    assert!(!b64.is_empty());

    // 4. Render slide with path writes file
    let out_png = scratch.join("rendered.png");
    let req_path = json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "render.slide",
        "params": { "token": token, "width": 320, "path": out_png.to_string_lossy().to_string() }
    });
    let res_path = dispatch(&mut host, &req_path, token);
    assert!(res_path.get("result").is_some());
    assert_eq!(res_path["result"]["width"], 320);
    assert_eq!(res_path["result"]["height"], 180);
    assert!(out_png.exists());
    let file_bytes = std::fs::read(&out_png).expect("read rendered png");
    assert!(file_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
}

#[test]
fn test_headless_media_source_resolves_files() {
    let scratch = scratch_dir("headless-media-res");
    let media_dir = scratch.join("media");
    std::fs::create_dir_all(&media_dir).expect("create media dir");
    let test_file = media_dir.join("photo.jpg");
    std::fs::write(&test_file, b"test-media-payload").expect("write test media");

    let host = HeadlessHost::new(
        Session::blank("Media Host"),
        Some(scratch.join("course.json")),
    );
    let fetch = host.media().get("photo.jpg");
    match fetch {
        coursecraft_render::MediaFetch::Ready(bytes) => {
            assert_eq!(&*bytes, b"test-media-payload");
        }
        other => panic!("expected Ready, got {other:?}"),
    }

    // Traversal or missing
    let missing = host.media().get("nonexistent.png");
    assert_eq!(missing, coursecraft_render::MediaFetch::Missing);

    let traversal = host.media().get("../evil.png");
    assert_eq!(traversal, coursecraft_render::MediaFetch::Missing);
}

#[test]
fn question_insert_course_grades_by_clicking_the_button_and_reports_score() {
    use coursecraft_logic::{Effect, Input, Player};

    let mut session = Session::blank("Quiz");
    let inserted = session
        .execute("question.insert", &json!({ "slide": "slide1" }))
        .expect("question.insert");
    let button = inserted["button"]
        .as_str()
        .expect("submit button id")
        .to_owned();
    let finish = session
        .execute("course.add_finish_button", &json!({}))
        .expect("course.add_finish_button")["button"]
        .as_str()
        .expect("finish button id")
        .to_owned();

    let mut player = Player::new(&session.course).expect("valid player");
    player.handle(&Input::Start);
    player.handle(&Input::SelectChoice {
        choice: "a".to_owned(),
    });
    let effects = player.handle(&Input::Click { object: button });
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::QuestionAnswered { correct: true, .. })),
        "{effects:?}"
    );

    // The feedback dialog blocks Finish until the learner clicks Continue.
    let dialog = player.active_dialog_layer().expect("correct feedback");
    let continue_button = dialog
        .objects
        .iter()
        .find(|object| matches!(object.kind, coursecraft_course::ObjectKind::Button { .. }))
        .expect("feedback Continue button");
    let finish_click = Input::Click { object: finish };
    assert!(player.handle(&finish_click).is_empty());
    player.handle(&Input::Click {
        object: continue_button.id.clone(),
    });
    assert!(!player.dialog_layer_open());

    let effects = player.handle(&finish_click);
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::Score { percent: 100, .. })),
        "{effects:?}"
    );
    assert!(
        effects.iter().any(|effect| matches!(effect, Effect::Exit)),
        "{effects:?}"
    );
}

#[test]
fn headless_save_ccraft_preserves_opened_media() {
    let scratch = scratch_dir("headless-save-ccraft-media");
    let ccraft_path = scratch.join("course.ccraft");
    let mut initial = Session::blank("With Media").course;
    initial.title = "With Media".to_owned();
    initial.player.logo = Some("logo.png".to_owned());
    let media = vec![("logo.png".to_owned(), b"fake-png-payload".to_vec())];
    let bytes = coursecraft_format::save_project(&initial, &media).expect("save initial ccraft");
    std::fs::write(&ccraft_path, bytes).expect("write initial ccraft");

    let mut host = HeadlessHost::new(Session::blank("Empty"), None);
    let token = "test-token";

    let open_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "file.open",
        "params": { "token": token, "path": ccraft_path.to_string_lossy().to_string() }
    });
    let open_res = dispatch(&mut host, &open_req, token);
    assert!(open_res.get("result").is_some(), "open failed: {open_res}");

    let save_req = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "file.save",
        "params": { "token": token }
    });
    let save_res = dispatch(&mut host, &save_req, token);
    assert!(save_res.get("result").is_some(), "save failed: {save_res}");

    let saved_bytes = std::fs::read(&ccraft_path).expect("read saved ccraft");
    let reopened = coursecraft_format::open_project(&saved_bytes).expect("reopen saved ccraft");
    assert_eq!(reopened.media, media);
}

#[test]
fn test_course_get_pointer_matches_full_course_json() {
    let mut session = Session::blank("Pointer Parity");
    session
        .course
        .strings
        .insert("next".into(), "Continue".into());
    let mut host = HeadlessHost::new(session, None);
    let token = "";
    let full = serde_json::to_value(host.course()).unwrap();

    for ptr in [
        "/title",
        "title",
        "/scenes/0/slides/0/title",
        "/scenes/0/slides/0",
        "/strings/next",
        "/player",
    ] {
        let req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "course.get",
            "params": { "pointer": ptr }
        });
        let res = dispatch(&mut host, &req, token);
        let norm = if ptr.starts_with('/') {
            ptr.to_owned()
        } else {
            format!("/{ptr}")
        };
        assert_eq!(
            res["result"],
            full.pointer(&norm).cloned().unwrap(),
            "mismatch for pointer {ptr}"
        );
    }

    for missing in [
        "/variables",
        "/theme",
        "/start_slide",
        "/feedback_layouts",
        "/scenes/99/slides/0",
        "/scenes/01/slides/0",
        "/nonexistent/field",
    ] {
        let req = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "course.get",
            "params": { "pointer": missing }
        });
        let res = dispatch(&mut host, &req, token);
        assert_eq!(
            res["error"]["code"], -32004,
            "expected not found for {missing}: {res}"
        );
    }
}

#[test]
fn test_course_get_pointer_reads_feedback_layouts() {
    let mut session = Session::blank("Layouts Pointer");
    session
        .execute("feedback_layouts.init", &json!({}))
        .expect("init layouts");
    let mut host = HeadlessHost::new(session, None);
    let token = "";
    let req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "course.get",
        "params": { "pointer": "/feedback_layouts" }
    });
    let res = dispatch(&mut host, &req, token);
    assert_eq!(
        res["result"]["id"], "feedback_layouts",
        "pointer /feedback_layouts should reach the layouts slide: {res}"
    );
    let req = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "course.get",
        "params": { "pointer": "/feedback_layouts/layers/0/id" }
    });
    let res = dispatch(&mut host, &req, token);
    assert_eq!(res["result"], "correct", "{res}");
}

#[test]
fn m31_06_headless_open_path_course_json_with_sibling_media_saves_to_ccraft() {
    let scratch = scratch_dir("m31-06-open-path-json-media");
    let json_dir = scratch.join("course_dir");
    std::fs::create_dir_all(json_dir.join("media")).expect("create media dir");
    let png_bytes = b"\x89PNG\r\n\x1a\nsibling-media-bytes".to_vec();
    std::fs::write(json_dir.join("media/hero.png"), &png_bytes).expect("write sibling media");

    let mut course = coursecraft_course::Course::from_json(include_str!(
        "../../../examples/hello-course/course.json"
    ))
    .expect("hello course");
    course.title = "Sibling Media".to_owned();
    let mut obj = course.scenes[0].slides[0].objects[0].clone();
    obj.id = "hero-img".to_owned();
    obj.kind = coursecraft_course::ObjectKind::Image {
        zoomable: false,
        adjust: None,
        reflection: None,
        soft_edge: None,
        effect_3d: None,
        frame: None,
        src: "hero.png".to_owned(),
        alt: "Hero".to_owned(),
        crop: None,
        outline: None,
        shape: None,
        compression: None,
    };
    course.scenes[0].slides[0].objects.push(obj);

    let json_path = json_dir.join("course.json");
    std::fs::write(
        &json_path,
        format!("{}\n", course.to_json().expect("serialize")),
    )
    .expect("write course.json");

    let mut host = HeadlessHost::open_path(&json_path).expect("open_path course.json");
    let out_ccraft = scratch.join("out.ccraft");
    host.save(Some(&out_ccraft)).expect("save to ccraft");

    // A second in-place save must still keep the media even after target changed.
    host.save(None).expect("second in-place save");

    let bytes = std::fs::read(&out_ccraft).expect("read out.ccraft");
    let reopened = coursecraft_format::open_project(&bytes).expect("reopen out.ccraft");
    assert_eq!(reopened.media, vec![("hero.png".to_owned(), png_bytes)]);
}

#[test]
fn r2_02_headless_open_streaming_ccraft_and_errors() {
    let scratch = scratch_dir("r2-02-headless-open-streaming");
    let ccraft_path = scratch.join("streaming.ccraft");
    let missing_path = scratch.join("does-not-exist.ccraft");
    let corrupt_path = scratch.join("corrupt.ccraft");

    let initial = Session::blank("Streaming Open Course").course;
    let payload = b"\x89PNG\r\n\x1a\nstreaming-ccraft-media".to_vec();
    let media = vec![("hero.png".to_owned(), payload.clone())];
    let bytes = coursecraft_format::save_project(&initial, &media).expect("save ccraft");
    std::fs::write(&ccraft_path, bytes).expect("write ccraft");

    let mut host = HeadlessHost::new(Session::blank("Empty"), None);
    let title = host
        .open(&ccraft_path, true)
        .expect("streaming open succeeds");
    assert_eq!(title, "Streaming Open Course");
    assert_eq!(host.course().title, "Streaming Open Course");
    match host.media().get("hero.png") {
        coursecraft_render::MediaFetch::Ready(found) => {
            assert_eq!(found.as_ref(), payload.as_slice());
        }
        other => panic!("expected Ready media bytes, got {other:?}"),
    }

    let missing_err = host
        .open(&missing_path, true)
        .expect_err("missing ccraft must fail");
    assert!(
        matches!(missing_err, crate::HostError::Io(_)),
        "expected HostError::Io, got {missing_err:?}"
    );

    std::fs::write(&corrupt_path, b"not a valid zip archive").expect("write corrupt ccraft");
    let corrupt_err = host
        .open(&corrupt_path, true)
        .expect_err("corrupt ccraft must fail");
    assert!(
        matches!(corrupt_err, crate::HostError::Engine(_)),
        "expected HostError::Engine, got {corrupt_err:?}"
    );
}

#[test]
fn m53_b43_client_rejects_out_of_range_port_and_oversized_line() {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    let scratch = scratch_dir("m53-b43-client");

    // Port > u16::MAX must be rejected as Discovery error rather than truncated.
    std::fs::write(
        scratch.join("control.json"),
        r#"{"port": 70000, "token": "abc"}"#,
    )
    .expect("write control.json");
    let err = ControlClient::connect_from_config(&scratch)
        .err()
        .expect("out-of-range port must fail");
    assert!(
        matches!(err, crate::ClientError::Discovery(_)),
        "expected Discovery error, got {err:?}"
    );

    // Port 0 must also be rejected.
    std::fs::write(
        scratch.join("control.json"),
        r#"{"port": 0, "token": "abc"}"#,
    )
    .expect("write control.json");
    let err = ControlClient::connect_from_config(&scratch)
        .err()
        .expect("port 0 must fail");
    assert!(
        matches!(err, crate::ClientError::Discovery(_)),
        "expected Discovery error, got {err:?}"
    );

    // Oversized response line (> 16 MiB) must be rejected by read_line_capped.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let handle = std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut req = String::new();
            let _ = reader.read_line(&mut req);
            let mut big = vec![b'a'; 16 * 1024 * 1024 + 64];
            big.push(b'\n');
            let _ = stream.write_all(&big);
            let _ = stream.flush();
        }
    });

    let mut client = ControlClient::connect(port, "tok").expect("connect");
    let call_err = client
        .call("session.info", json!({}))
        .expect_err("oversized response must fail");
    assert!(
        matches!(
            call_err,
            crate::ClientError::Io(ref io_err) if io_err.kind() == std::io::ErrorKind::InvalidData
        ),
        "expected Io(InvalidData), got {call_err:?}"
    );

    let _ = handle.join();
}

#[test]
fn m54_i15_prove_accepts_lti_and_web_standards() {
    let mut host = HeadlessHost::new(Session::blank("Prove Standards"), None);
    for std_name in ["lti", "web"] {
        let req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "course.prove",
            "params": { "standard": std_name, "seeds": 1 }
        });
        let resp = dispatch(&mut host, &req, "");
        assert!(
            resp.get("error").is_none(),
            "course.prove with standard={std_name} failed: {resp:?}"
        );
        assert!(resp.get("result").is_some(), "expected result: {resp:?}");
    }
}

#[test]
fn course_report_returns_buckets_and_markdown() {
    let mut host = HeadlessHost::new(Session::blank("Report"), None);
    let req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "course.report",
        "params": { "standard": "scorm2004", "seeds": 1, "view": "slide" }
    });
    let resp = dispatch(&mut host, &req, "");
    let result = resp.get("result").unwrap_or_else(|| panic!("{resp:?}"));
    assert_eq!(result["target"], "scorm2004");
    assert_eq!(result["test_course"]["status"], "ran");
    assert!(result["counts"]["nothing_to_do"].is_u64());
    assert!(result["ready_to_publish"].is_boolean());
    let markdown = result["markdown"].as_str().unwrap_or_default();
    assert!(markdown.contains("Checked for: SCORM 2004"), "{markdown}");

    let req = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "course.report",
        "params": { "test": false }
    });
    let resp = dispatch(&mut host, &req, "");
    assert_eq!(
        resp["result"]["test_course"]["status"], "not_run",
        "{resp:?}"
    );

    for bad in [
        json!({ "view": "page" }),
        json!({ "test": "yes" }),
        json!({ "standard": 3 }),
    ] {
        let req = json!({ "jsonrpc": "2.0", "id": 3, "method": "course.report", "params": bad });
        let resp = dispatch(&mut host, &req, "");
        assert!(
            resp.get("error").is_some(),
            "{bad} should be refused: {resp:?}"
        );
    }
}

#[test]
fn m105_s10_comments_list_export_and_import_dispatch() {
    let mut host = HeadlessHost::new(Session::blank("Comments"), None);
    host.session
        .execute(
            "comment.add",
            &json!({ "slide_id": "slide1", "text": "Fix this", "reviewer": "Ana" }),
        )
        .expect("add comment");

    let listed = dispatch(
        &mut host,
        &json!({ "jsonrpc": "2.0", "id": 1, "method": "comments.list", "params": {} }),
        "",
    );
    let result = listed.get("result").expect("comments.list result");
    assert_eq!(result["count"], 1);
    assert_eq!(result["comments"][0]["status"], "open");
    assert!(
        result["comments"][0]["slide"]
            .as_str()
            .is_some_and(|label| label.starts_with("Slide 1:")),
        "{result}"
    );
    assert_eq!(result["comments"][0]["slide_deleted"], false);

    for bad in [
        json!({ "status": "done" }),
        json!({ "status": "" }),
        json!({ "status": 3 }),
    ] {
        let resp = dispatch(
            &mut host,
            &json!({
                "jsonrpc": "2.0", "id": 2, "method": "comments.list", "params": bad
            }),
            "",
        );
        assert_eq!(
            resp["error"]["code"], -32602,
            "bad status refused: {resp:?}"
        );
    }

    let exported = dispatch(
        &mut host,
        &json!({ "jsonrpc": "2.0", "id": 3, "method": "comments.export", "params": {} }),
        "",
    );
    let result = exported.get("result").expect("comments.export result");
    assert_eq!(result["count"], 1);
    assert!(
        result["csv"]
            .as_str()
            .is_some_and(|csv| csv.contains("Fix this")),
        "{result}"
    );

    let csv = "comment_id,reply_to,slide_id,slide,layer,x,y,time_ms,reviewer,date,comment,status,course_id,course_version\n\
               c-new,,slide1,,,,,,Ben,2026-12-21T11:00:00Z,New note,open,,1\n";
    let imported = dispatch(
        &mut host,
        &json!({
            "jsonrpc": "2.0", "id": 4, "method": "comments.import",
            "params": { "csv": csv }
        }),
        "",
    );
    let result = imported.get("result").expect("comments.import result");
    assert_eq!(result["new"], 1);
    assert_eq!(host.session.course.comments.len(), 2);

    for bad in [
        json!({}),
        json!({ "csv": 3 }),
        json!({ "csv": ["ok", 3] }),
        json!({ "csvs": [] }),
    ] {
        let resp = dispatch(
            &mut host,
            &json!({
                "jsonrpc": "2.0", "id": 5, "method": "comments.import", "params": bad
            }),
            "",
        );
        assert_eq!(
            resp["error"]["code"], -32602,
            "bad import refused: {resp:?}"
        );
    }
}

#[test]
fn m54_i15_preview_run_inputs_respects_seed() {
    use coursecraft_course::{BankDraw, QuestionBank};

    let mut q_session = Session::blank("Question Template");
    q_session
        .execute("question.insert", &json!({ "slide": "slide1" }))
        .expect("insert question");
    let template = q_session.course.slides().next().expect("q slide").clone();

    let mut session = Session::blank("Seeded Draw");
    let first_id = session
        .course
        .slides()
        .next()
        .expect("first slide")
        .id
        .clone();
    let bank_slides: Vec<_> = (1..=5)
        .map(|i| {
            let mut s = template.clone();
            s.id = format!("bq{i}");
            s.title = format!("Question {i}");
            s.draw = None;
            s
        })
        .collect();
    session.course.banks.push(QuestionBank {
        id: "bank1".into(),
        title: "Bank One".into(),
        slides: bank_slides,
    });
    session
        .course
        .slide_mut(&first_id)
        .expect("first slide")
        .draw = Some(BankDraw {
        bank: "bank1".into(),
        count: 1,
        ..BankDraw::default()
    });
    let mut host = HeadlessHost::new(session, None);

    let mut drawn_slides = std::collections::HashSet::new();
    for seed in 1_u64..=10 {
        let req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "preview.run_inputs",
            "params": {
                "inputs": [{ "input": "start" }],
                "seed": seed
            }
        });
        let resp = dispatch(&mut host, &req, "");
        assert!(resp.get("error").is_none(), "seed={seed} failed: {resp:?}");
        let effects = resp["result"]["effects"].as_array().expect("effects array");
        let slide_id = effects
            .iter()
            .find_map(|e| e.get("slide").and_then(serde_json::Value::as_str))
            .expect("show_slide effect");
        drawn_slides.insert(slide_id.to_owned());

        // Same seed must be deterministic.
        let resp2 = dispatch(&mut host, &req, "");
        assert_eq!(resp["result"], resp2["result"]);
    }
    assert!(
        drawn_slides.len() > 1,
        "different seeds should draw different slides: {drawn_slides:?}"
    );

    // Invalid seed must return CODE_INVALID_PARAMS (-32602).
    let bad_req = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "preview.run_inputs",
        "params": {
            "inputs": [{ "input": "start" }],
            "seed": "abc"
        }
    });
    let bad_resp = dispatch(&mut host, &bad_req, "");
    assert_eq!(bad_resp["error"]["code"], -32602, "{bad_resp:?}");
}

#[test]
fn m54_i15_validate_includes_undrawable_char_warnings() {
    // Installed fonts can map private-use characters. Use a Unicode
    // noncharacter so this checks a missing glyph even on those machines.
    let mut session = Session::blank("Missing glyph");
    session.course.title = "Course \u{10FFFF}".to_owned();
    let mut host = HeadlessHost::new(session, None);

    let req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "course.validate",
        "params": {}
    });
    let resp = dispatch(&mut host, &req, "");
    assert!(resp.get("error").is_none(), "{resp:?}");
    let issues = resp["result"].as_array().expect("issues array");
    assert!(
        issues.iter().any(|i| {
            i["severity"] == "warning"
                && i["path"] == "/title"
                && i["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("U+10FFFF"))
        }),
        "expected undrawable char warning in {issues:?}"
    );
}

#[test]
fn m55a_m02_headless_json_save_io_error_has_no_zip_prefix() {
    let scratch = scratch_dir("m55a-m02-json-io-err");
    let mut host = HeadlessHost::new(Session::blank("Json Save Error"), None);
    host.session.course.player.logo = Some("pic.png".to_owned());
    host.media_source
        .set_in_memory(&[("pic.png".to_owned(), b"PNG".to_vec())]);
    // Block the sibling media/ directory with a regular file to trigger an I/O error.
    let out = scratch.join("out");
    std::fs::create_dir_all(&out).expect("create out");
    std::fs::write(out.join("media"), b"blocking file").expect("write media blocker");
    let err = host
        .save(Some(&out.join("course.json")))
        .expect_err("save must fail when media is blocked by a file");
    match err {
        crate::HostError::Io(msg) => {
            assert!(
                !msg.contains("zip error:"),
                "bare .json save error must not claim a zip error: {msg}"
            );
        }
        other => panic!("expected HostError::Io, got {other:?}"),
    }
}

#[test]
#[ignore = "m90 benchmark: run in release"]
fn m90_t1_bench_large_project_open_save() {
    const SLIDES: usize = 40;
    const BLOB_BYTES: usize = 1024 * 1024;

    let scratch = scratch_dir("m90-bench-large-project");
    let ccraft_path = scratch.join("large.ccraft");

    let mut slides_json = Vec::with_capacity(SLIDES);
    let mut media = Vec::with_capacity(SLIDES);
    for i in 0..SLIDES {
        let name = format!("blob_{i:02}.png");
        // Deterministic incompressible-ish pattern per blob.
        let mut buf = vec![0u8; BLOB_BYTES];
        let mut x = (i as u32).wrapping_add(1).wrapping_mul(0x9E37_79B9);
        for chunk in buf.as_chunks_mut::<4>().0 {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            chunk.copy_from_slice(&x.to_le_bytes());
        }
        slides_json.push(format!(
            r#"{{"id":"s-{i}","title":"Slide {i}","duration_ms":1000,"objects":[{{"id":"img-{i}","name":"Image {i}","kind":{{"type":"image","src":"{name}"}},"frame":{{"x":0,"y":0,"w":640,"h":360}}}}]}}"#
        ));
        media.push((name, buf));
    }

    let course_json = format!(
        r#"{{"schema_version":1,"id":"m90-large","title":"M90 Large","scenes":[{{"id":"sc1","title":"Scene 1","slides":[{}]}}]}}"#,
        slides_json.join(",")
    );
    let course = coursecraft_course::Course::from_json(&course_json).expect("large course parses");
    let mut host = HeadlessHost::new(Session::new(course), Some(ccraft_path.clone()));
    host.media_source.set_in_memory(&media);

    let t0 = std::time::Instant::now();
    host.save(Some(&ccraft_path)).expect("first save succeeds");
    let first_save_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let t1 = std::time::Instant::now();
    let opened =
        coursecraft_format::open_ccraft_file(&ccraft_path).expect("open_ccraft_file succeeds");
    let open_ms = t1.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(opened.media.len(), SLIDES);

    let mut save_times = Vec::with_capacity(3);
    for _ in 0..3 {
        let t = std::time::Instant::now();
        host.save(Some(&ccraft_path)).expect("repeat save succeeds");
        save_times.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    save_times.sort_by(f64::total_cmp);
    let median_save_ms = save_times[1];

    println!("m90-bench large_project_save_first: {first_save_ms:.1} ms (40 MiB)");
    println!("m90-bench large_project_open: {open_ms:.1} ms (40 MiB)");
    println!("m90-bench large_project_save_median: {median_save_ms:.1} ms (median of 3, 40 MiB)");

    let _ = std::fs::remove_dir_all(&scratch);
}

#[test]
fn m90_t3_headless_save_reuses_arc_media_without_copy() {
    use coursecraft_render::{MediaFetch, MediaSource};

    let course_json = r#"{"schema_version":1,"id":"arc-save","title":"Arc Save","scenes":[{"id":"sc1","title":"Scene 1","slides":[{"id":"s-0","title":"Slide 0","duration_ms":1000,"objects":[{"id":"img-0","name":"Image","kind":{"type":"image","src":"pic.png"},"frame":{"x":0,"y":0,"w":100,"h":100}}]}]}]}"#;
    let course = coursecraft_course::Course::from_json(course_json).expect("course parses");
    let mut host = HeadlessHost::new(Session::new(course), None);
    let payload = vec![0xAB_u8; 4096];
    host.media_source
        .set_in_memory(&[("pic.png".to_string(), payload.clone())]);

    let source_arc = match host.media_source.get("pic.png") {
        MediaFetch::Ready(bytes) => bytes,
        other => panic!("expected Ready, got {other:?}"),
    };

    let collected = host
        .collect_media_for_save()
        .expect("collect_media_for_save succeeds");
    assert_eq!(collected.len(), 1);
    assert_eq!(collected[0].0, "pic.png");
    assert!(
        std::sync::Arc::ptr_eq(&source_arc, &collected[0].1),
        "collect_media_for_save must reuse the Arc<[u8]> without copying"
    );

    let scratch = scratch_dir("m90-t3-arc-save");
    let ccraft_path = scratch.join("out.ccraft");
    host.save(Some(&ccraft_path))
        .expect(".ccraft save succeeds");
    let reopened =
        coursecraft_format::open_ccraft_file(&ccraft_path).expect(".ccraft reopen succeeds");
    assert_eq!(
        reopened.media,
        vec![("pic.png".to_string(), payload.clone())]
    );

    let folder_path = scratch.join("out.ccraft-folder");
    host.save(Some(&folder_path)).expect("folder save succeeds");
    let folder_bytes =
        std::fs::read(folder_path.join("media/pic.png")).expect("folder media written");
    assert_eq!(folder_bytes, payload);

    let _ = std::fs::remove_dir_all(&scratch);
}

#[test]
fn headless_host_bare_course_json_round_trips_checks_json() {
    use coursecraft_course::CHECKS_FILE;

    let scratch = scratch_dir("bare-course-json-checks");
    let json_path = scratch.join("course.json");
    let course = coursecraft_course::Course::from_json(
        r#"{"schema_version":1,"id":"c","title":"Course","scenes":[{"id":"sc","title":"S","slides":[{"id":"s1","title":"One","objects":[{"id":"img1","kind":{"type":"image","src":"a.png","alt":""},"frame":{"x":10,"y":10,"w":100,"h":100}}]}]}]}"#,
    )
    .expect("course");
    std::fs::write(&json_path, format!("{}\n", course.to_json().expect("json")))
        .expect("write course.json");

    let mut host = HeadlessHost::open_path(&json_path).expect("open bare course.json");
    host.session
        .execute(
            "course.accept_finding",
            &serde_json::json!({ "check": "alt-text", "slide": "s1", "object": "img1", "accept": true }),
        )
        .expect("accept finding");
    host.save(None).expect("save bare course.json");
    assert!(
        scratch.join(CHECKS_FILE).is_file(),
        "checks.json must be written"
    );

    let reopened = HeadlessHost::open_path(&json_path).expect("reopen bare course.json");
    assert_eq!(
        reopened.course().accepted_checks.len(),
        1,
        "reopening bare course.json must load sibling checks.json"
    );

    let _ = std::fs::remove_dir_all(&scratch);
}
