//! Tests for coursecraft-mcp over in-memory pipes.

use std::io::Cursor;

use coursecraft_control::HeadlessHost;
use coursecraft_course::Course;
use coursecraft_engine::Session;
use serde_json::{Value as Json, json};

use crate::serve;

fn run_mcp_exchange(input_lines: &[Json], host: &mut HeadlessHost) -> Vec<Json> {
    let mut input_bytes = Vec::new();
    for msg in input_lines {
        let mut s = serde_json::to_string(msg).expect("serialize msg");
        s.push('\n');
        input_bytes.extend_from_slice(s.as_bytes());
    }

    let reader = Cursor::new(input_bytes);
    let mut writer = Vec::new();

    serve(reader, &mut writer, host).expect("serve exchange");

    let output_str = String::from_utf8(writer).expect("utf8 output");
    output_str
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("parse response line"))
        .collect()
}

#[test]
fn test_mcp_initialize_handshake() {
    let mut host = HeadlessHost::new(Session::blank("Handshake Test"), None);

    let messages = vec![
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "claude-code", "version": "1.0" }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized",
            "params": {}
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "ping",
            "params": {}
        }),
    ];

    let responses = run_mcp_exchange(&messages, &mut host);
    // notifications/initialized produces no response, so 2 responses total
    assert_eq!(responses.len(), 2);

    // Initialize response
    let init_res = &responses[0];
    assert_eq!(init_res["id"], 1);
    assert_eq!(init_res["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(init_res["result"]["serverInfo"]["name"], "coursecraft");
    assert!(init_res["result"]["capabilities"]["tools"].is_object());

    // Ping response
    let ping_res = &responses[1];
    assert_eq!(ping_res["id"], 2);
    assert!(ping_res["result"].is_object());
}

#[test]
fn test_mcp_tools_list_contains_every_tool_with_schema() {
    let mut host = HeadlessHost::new(Session::blank("Tools List Test"), None);

    let messages = vec![json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/list",
        "params": {}
    })];

    let responses = run_mcp_exchange(&messages, &mut host);
    assert_eq!(responses.len(), 1);

    let tools = responses[0]["result"]["tools"]
        .as_array()
        .expect("tools array");
    assert_eq!(tools.len(), 20);

    let expected_names = [
        "command_list",
        "command_run",
        "command_batch",
        "course_inspect",
        "validate",
        "prove",
        "course_report",
        "simulate",
        "selection_get",
        "selection_set",
        "undo",
        "redo",
        "session_info",
        "file_save",
        "file_open",
        "comments_list",
        "comments_export",
        "import_feedback",
        "render_preview",
    ];

    for name in expected_names {
        let tool = tools
            .iter()
            .find(|t| t["name"] == name)
            .unwrap_or_else(|| panic!("missing tool {name}"));
        assert!(!tool["description"].as_str().unwrap().is_empty());
        assert_eq!(tool["inputSchema"]["type"], "object");
    }
}

#[test]
fn test_mcp_tools_call_command_run() {
    let mut host = HeadlessHost::new(Session::blank("Command Run Test"), None);

    let messages = vec![json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "command_run",
            "arguments": {
                "id": "slide.add",
                "params": { "title": "New MCP Slide" }
            }
        }
    })];

    let responses = run_mcp_exchange(&messages, &mut host);
    assert_eq!(responses.len(), 1);

    let res = &responses[0]["result"];
    assert!(res["isError"].is_null() || res["isError"] == false);
    let content = res["content"].as_array().expect("content array");
    assert_eq!(content[0]["type"], "text");
    let text = content[0]["text"].as_str().expect("text");
    assert!(text.contains("id"));
}

#[test]
fn test_mcp_tools_call_is_error_result_for_bad_command() {
    let mut host = HeadlessHost::new(Session::blank("Bad Command Test"), None);

    let messages = vec![json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "command_run",
            "arguments": {
                "id": "trigger.add",
                "params": {
                    "slide": "slide1",
                    "trigger": { "action": { "action": "show_layer", "layer": "ghost" }, "when": { "event": "submit" } }
                }
            }
        }
    })];

    let responses = run_mcp_exchange(&messages, &mut host);
    assert_eq!(responses.len(), 1);

    // In MCP, tool errors return isError: true inside result, not a JSON-RPC error
    assert!(responses[0].get("error").is_none());
    let res = &responses[0]["result"];
    assert_eq!(res["isError"], true);
    let content = res["content"].as_array().expect("content array");
    let text = content[0]["text"].as_str().expect("text");
    assert!(text.contains("ghost"));
}

#[test]
fn test_mcp_unknown_method_error() {
    let mut host = HeadlessHost::new(Session::blank("Unknown Method Test"), None);

    let messages = vec![json!({
        "jsonrpc": "2.0",
        "id": 42,
        "method": "nonexistent/rpc_method",
        "params": {}
    })];

    let responses = run_mcp_exchange(&messages, &mut host);
    assert_eq!(responses.len(), 1);

    let err = &responses[0]["error"];
    assert_eq!(err["code"], -32601);
    assert!(
        err["message"]
            .as_str()
            .unwrap()
            .contains("Method not found")
    );
}

#[test]
fn test_mcp_rebuild_hello_course_through_command_batch() {
    let script_text = include_str!("../../../examples/hello-course/rebuild.script.json");
    let expected_text = include_str!("../../../examples/hello-course/course.json");
    let expected = Course::from_json(expected_text).expect("expected hello-course");

    let steps: Vec<Json> = serde_json::from_str(script_text).expect("parse rebuild script");

    let mut host = HeadlessHost::new(Session::blank("Initial Title"), None);

    let messages = vec![
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "command_batch",
                "arguments": {
                    "steps": steps
                }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "course_inspect",
                "arguments": {}
            }
        }),
    ];

    let responses = run_mcp_exchange(&messages, &mut host);
    assert_eq!(responses.len(), 2);

    // Verify batch succeeded
    assert!(
        responses[0]["result"]["isError"].is_null() || responses[0]["result"]["isError"] == false
    );

    // Verify rebuilt course equals expected course. The script deletes the blank
    // course's first slide and scene; the remembered ids are author-only bookkeeping.
    let mut rebuilt = host.session.course.clone();
    rebuilt.editor.retired_ids.clear();
    assert_eq!(rebuilt, expected);

    // Verify course_inspect returned the expected course JSON
    let inspect_content = responses[1]["result"]["content"][0]["text"]
        .as_str()
        .expect("text content");
    let mut inspected_course = Course::from_json(inspect_content).expect("parse inspected course");
    inspected_course.editor.retired_ids.clear();
    assert_eq!(inspected_course, expected);
}

#[test]
fn test_mcp_tools_call_render_preview() {
    let expected_text = include_str!("../../../examples/hello-course/course.json");
    let course = Course::from_json(expected_text).expect("hello-course");

    let mut host = HeadlessHost::new(Session::new(course), None);

    let messages = vec![json!({
        "jsonrpc": "2.0",
        "id": 10,
        "method": "tools/call",
        "params": {
            "name": "render_preview",
            "arguments": {
                "slide": "s-intro",
                "width": 960,
                "mode": "authoring"
            }
        }
    })];

    let responses = run_mcp_exchange(&messages, &mut host);
    assert_eq!(responses.len(), 1);

    let res = &responses[0]["result"];
    assert!(res["isError"].is_null() || res["isError"] == false);
    let content = res["content"].as_array().expect("content array");
    assert_eq!(content.len(), 2);

    // Block 0: image block
    assert_eq!(content[0]["type"], "image");
    assert_eq!(content[0]["mimeType"], "image/png");
    let b64 = content[0]["data"].as_str().expect("base64 string");
    assert!(!b64.is_empty());
    use base64::Engine as _;
    let decoded_png = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .expect("valid base64");
    assert!(
        decoded_png.starts_with(b"\x89PNG\r\n\x1a\n"),
        "decoded base64 must have PNG signature"
    );

    // Block 1: text block "<slide title> — <w>×<h>, mode"
    assert_eq!(content[1]["type"], "text");
    let text = content[1]["text"].as_str().expect("text string");
    assert_eq!(text, "Welcome — 960×540, authoring");
}

#[test]
fn attached_server_starts_without_the_app_and_finds_it_when_it_opens() {
    use coursecraft_control::ControlServer;

    use crate::{AttachedEditor, McpBackend};

    let dir = std::env::temp_dir().join(format!("coursecraft-attach-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");

    // No app yet: a clear error, and the backend survives it.
    let mut attached = AttachedEditor::new(dir.clone());
    let err = attached
        .call("session.info", json!({}))
        .expect_err("no app is running");
    assert!(err.contains("Open the desktop app"), "{err}");

    // The app opens: the same backend reaches it, with no restart.
    let server = ControlServer::start(Some(&dir)).expect("start server");
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let caller = {
        let done = done.clone();
        std::thread::spawn(move || {
            let result = attached.call("session.info", json!({}));
            done.store(true, std::sync::atomic::Ordering::SeqCst);
            result
        })
    };
    let mut host = HeadlessHost::new(Session::blank("Opened later"), None);
    while !done.load(std::sync::atomic::Ordering::SeqCst) {
        server.poll(&mut host);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let info = caller.join().expect("caller").expect("reaches the app");
    assert_eq!(info["title"], "Opened later");
    drop(server);
    let _ = std::fs::remove_dir_all(&dir);
}

fn course_with_image(title: &str, src: &str) -> Course {
    let mut course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("hello course");
    course.title = title.to_owned();
    let mut obj = course.scenes[0].slides[0].objects[0].clone();
    obj.id = "pic-1".to_owned();
    obj.kind = coursecraft_course::ObjectKind::Image {
        zoomable: false,
        adjust: None,
        reflection: None,
        soft_edge: None,
        effect_3d: None,
        frame: None,
        src: src.to_owned(),
        alt: "Pic".to_owned(),
        crop: None,
        outline: None,
        shape: None,
        compression: None,
    };
    course.scenes[0].slides[0].objects.push(obj);
    course
}

#[test]
fn m31_05_mcp_startup_open_ccraft_preserves_media_across_edit_and_save() {
    let dir = std::env::temp_dir().join(format!("coursecraft-m31-05-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");

    let ccraft_path = dir.join("deck.ccraft");
    let png_bytes = b"\x89PNG\r\n\x1a\nfake-png-m31-05".to_vec();
    let media = vec![("pic.png".to_owned(), png_bytes.clone())];
    let course = course_with_image("M31-05 Initial", "pic.png");
    let bytes = coursecraft_format::save_project(&course, &media).expect("save initial ccraft");
    std::fs::write(&ccraft_path, bytes).expect("write initial ccraft");

    let mut host = crate::open_headless_host(&ccraft_path).expect("startup open ccraft");

    let messages = vec![
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "command_run",
                "arguments": {
                    "id": "slide.add",
                    "params": { "title": "Edited Slide" }
                }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "file_save",
                "arguments": {}
            }
        }),
    ];

    let responses = run_mcp_exchange(&messages, &mut host);
    assert_eq!(responses.len(), 2);
    assert!(
        responses[0]["result"]["isError"].is_null() || responses[0]["result"]["isError"] == false,
        "command_run failed: {}",
        responses[0]
    );
    assert!(
        responses[1]["result"]["isError"].is_null() || responses[1]["result"]["isError"] == false,
        "file_save failed: {}",
        responses[1]
    );

    let saved_bytes = std::fs::read(&ccraft_path).expect("read saved ccraft");
    let reopened = coursecraft_format::open_project(&saved_bytes).expect("reopen ccraft");
    assert!(
        reopened.course.scenes[0]
            .slides
            .iter()
            .any(|s| s.title == "Edited Slide")
    );
    assert_eq!(reopened.media, vec![("pic.png".to_owned(), png_bytes)]);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m31_06_mcp_startup_open_folder_and_course_json_with_media_preserve_media() {
    let dir = std::env::temp_dir().join(format!("coursecraft-m31-06-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");

    // 1. .ccraft-folder startup open -> file_save -> media intact
    let folder = dir.join("proj.ccraft-folder");
    let png_bytes = b"\x89PNG\r\n\x1a\nfake-png-m31-06".to_vec();
    let media = vec![("pic.png".to_owned(), png_bytes.clone())];
    let course = course_with_image("M31-06 Folder", "pic.png");
    let mut record = coursecraft_format::FolderRecord::default();
    coursecraft_format::save_project_folder(&folder, &course, &media, &mut record)
        .expect("save initial folder");

    let mut host = crate::open_headless_host(&folder).expect("startup open folder");
    let save_msgs = vec![json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": "file_save", "arguments": {} }
    })];
    let res = run_mcp_exchange(&save_msgs, &mut host);
    assert!(
        res[0]["result"]["isError"].is_null() || res[0]["result"]["isError"] == false,
        "folder file_save failed: {}",
        res[0]
    );
    let reopened_folder = coursecraft_format::open_project_folder(&folder).expect("reopen folder");
    assert_eq!(
        reopened_folder.project.media,
        vec![("pic.png".to_owned(), png_bytes.clone())]
    );

    // 2. course.json with sibling media/ -> file_save to .ccraft preserves media
    let json_dir = dir.join("loose");
    std::fs::create_dir_all(json_dir.join("media")).expect("media dir");
    std::fs::write(json_dir.join("media/pic.png"), &png_bytes).expect("write sibling media");
    let json_course = course_with_image("M31-06 Json", "pic.png");
    let json_path = json_dir.join("course.json");
    std::fs::write(
        &json_path,
        format!("{}\n", json_course.to_json().expect("serialize")),
    )
    .expect("write course.json");

    let mut json_host = crate::open_headless_host(&json_path).expect("startup open course.json");
    let out_ccraft = dir.join("converted.ccraft");
    let convert_msgs = vec![json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "file_save",
            "arguments": { "path": out_ccraft.to_string_lossy().to_string() }
        }
    })];
    let convert_res = run_mcp_exchange(&convert_msgs, &mut json_host);
    assert!(
        convert_res[0]["result"]["isError"].is_null()
            || convert_res[0]["result"]["isError"] == false,
        "convert file_save failed: {}",
        convert_res[0]
    );
    let converted_bytes = std::fs::read(&out_ccraft).expect("read converted ccraft");
    let reopened_ccraft =
        coursecraft_format::open_project(&converted_bytes).expect("reopen converted ccraft");
    assert_eq!(
        reopened_ccraft.media,
        vec![("pic.png".to_owned(), png_bytes)]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tr_14_mcp_command_list_and_run_course_set_tracking() {
    let mut host = HeadlessHost::new(Session::blank("TR-14 MCP Tracking"), None);

    let messages = vec![
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "command_list",
                "arguments": {}
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "command_run",
                "arguments": {
                    "id": "course.set_tracking",
                    "params": {
                        "slides_viewed": { "mode": "at_least", "count": 2 },
                        "quiz": { "slide": null }
                    }
                }
            }
        }),
    ];

    let responses = run_mcp_exchange(&messages, &mut host);
    assert_eq!(responses.len(), 2);

    let list_res = &responses[0]["result"];
    assert!(list_res["isError"].is_null() || list_res["isError"] == false);
    let list_text = list_res["content"][0]["text"].as_str().expect("list text");
    assert!(
        list_text.contains("course.set_tracking"),
        "command_list must include course.set_tracking"
    );

    let run_res = &responses[1]["result"];
    assert!(run_res["isError"].is_null() || run_res["isError"] == false);
    let run_text = run_res["content"][0]["text"].as_str().expect("run text");
    assert!(run_text.contains("tracking"), "got: {run_text}");
    assert!(run_text.contains("at_least"), "got: {run_text}");
    assert_eq!(
        host.session.course.tracking,
        coursecraft_course::TrackingSettings {
            slides_viewed: Some(coursecraft_course::SlidesViewedTracking::AtLeast { count: 2 }),
            quiz: Some(coursecraft_course::QuizTracking { slide: None }),
        }
    );
}

#[test]
fn m51_s7_mcp_prove_tool_returns_report() {
    let raw = include_str!("../../../examples/hello-course/course.json");
    let course: Course = serde_json::from_str(raw).expect("parse hello-course");
    let mut host = HeadlessHost::new(Session::new(course), None);

    let messages = vec![json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "prove",
            "arguments": {}
        }
    })];

    let responses = run_mcp_exchange(&messages, &mut host);
    assert_eq!(responses.len(), 1);
    let res = &responses[0]["result"];
    assert!(res["isError"].is_null() || res["isError"] == false);
    let text = res["content"][0]["text"].as_str().expect("prove text");
    let report: Json = serde_json::from_str(text).expect("parse prove json");
    assert_eq!(report["passed"], true);
    assert!(
        report["plain_summary"]
            .as_str()
            .is_some_and(|s| s.contains("Pass works"))
    );

    // Invalid standard and invalid seeds must be rejected, not silently ignored.
    let invalid_msgs = vec![
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "prove",
                "arguments": { "standard": 123 }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "prove",
                "arguments": { "seeds": -1 }
            }
        }),
    ];
    let bad_responses = run_mcp_exchange(&invalid_msgs, &mut host);
    assert_eq!(bad_responses.len(), 2);
    assert_eq!(bad_responses[0]["result"]["isError"], true);
    assert_eq!(bad_responses[1]["result"]["isError"], true);
}

#[test]
fn m52_b18_notifications_produce_no_response() {
    let mut host = HeadlessHost::new(Session::blank("Notification Test"), None);

    let messages = vec![
        json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized",
            "params": {}
        }),
        json!({
            "jsonrpc": "2.0",
            "method": "notifications/cancelled",
            "params": { "requestId": 99, "reason": "user aborted" }
        }),
        json!({
            "jsonrpc": "2.0",
            "method": "notifications/roots/list_changed"
        }),
        json!({
            "jsonrpc": "2.0",
            "method": "notifications/custom",
            "params": { "flag": true }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "ping",
            "params": {}
        }),
    ];

    let responses = run_mcp_exchange(&messages, &mut host);
    assert_eq!(responses.len(), 1);
    assert_eq!(responses[0]["id"], 7);
    assert!(responses[0]["result"].is_object());
}

#[test]
fn m52_b18_request_missing_or_non_string_method_returns_invalid_request() {
    let mut host = HeadlessHost::new(Session::blank("Invalid Request Test"), None);

    let messages = vec![
        json!({
            "jsonrpc": "2.0",
            "id": 1
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": 123
        }),
        json!([1, 2, 3]),
    ];

    let responses = run_mcp_exchange(&messages, &mut host);
    assert_eq!(responses.len(), 3);

    assert_eq!(responses[0]["id"], 1);
    assert_eq!(responses[0]["error"]["code"], -32600);

    assert_eq!(responses[1]["id"], 2);
    assert_eq!(responses[1]["error"]["code"], -32600);

    assert_eq!(responses[2]["id"], Json::Null);
    assert_eq!(responses[2]["error"]["code"], -32600);
}

#[test]
fn m53_b43_mcp_file_save_and_tools_reject_mistyped_params_without_overwriting() {
    let dir = std::env::temp_dir().join(format!("coursecraft-mcp-b43-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let course_path = dir.join("course.json");

    let initial_course = Session::blank("Initial Title").course;
    std::fs::write(
        &course_path,
        format!("{}\n", initial_course.to_json().expect("serialize")),
    )
    .expect("write initial course");

    let mut host = HeadlessHost::open_path(&course_path).expect("open_path");

    // Direct dispatch checks: mistyped file.save path and render.slide path return -32602.
    let dispatch_resp = coursecraft_control::dispatch(
        &mut host,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "file.save",
            "params": { "path": 123 }
        }),
        "",
    );
    assert_eq!(dispatch_resp["error"]["code"], -32602);
    let render_path_resp = coursecraft_control::dispatch(
        &mut host,
        &json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "render.slide",
            "params": { "path": 123 }
        }),
        "",
    );
    assert_eq!(render_path_resp["error"]["code"], -32602);

    // Modify title in memory, then call MCP tools with mistyped args.
    let messages = vec![
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "command_run",
                "arguments": { "id": "course.set_title", "params": { "title": "Modified Title" } }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "file_save",
                "arguments": { "path": 123 }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "file_open",
                "arguments": { "path": course_path.to_string_lossy(), "force": "yes" }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "course_inspect",
                "arguments": { "pointer": 123 }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "render_preview",
                "arguments": { "slide": 123 }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": {
                "name": "render_preview",
                "arguments": { "mode": 123 }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/call",
            "params": {
                "name": "render_preview",
                "arguments": { "width": "wide" }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 8,
            "method": "tools/call",
            "params": {
                "name": "render_preview",
                "arguments": { "at_ms": "now" }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 9,
            "method": "tools/call",
            "params": {
                "name": "render_preview",
                "arguments": { "layers": "layer1" }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "tools/call",
            "params": {
                "name": "render_preview",
                "arguments": { "layers": [123] }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "tools/call",
            "params": {
                "name": "simulate",
                "arguments": { "inputs": [], "start_slide": 123 }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 12,
            "method": "tools/call",
            "params": {
                "name": "selection_set",
                "arguments": { "slide": 123 }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 13,
            "method": "tools/call",
            "params": {
                "name": "selection_set",
                "arguments": { "layer": 123 }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 14,
            "method": "tools/call",
            "params": {
                "name": "selection_set",
                "arguments": { "object": 123 }
            }
        }),
    ];

    let responses = run_mcp_exchange(&messages, &mut host);
    assert_eq!(responses.len(), 14);
    assert_ne!(responses[0]["result"]["isError"], true);
    for (idx, resp) in responses.iter().enumerate().skip(1) {
        assert_eq!(
            resp["result"]["isError"],
            true,
            "tool call {} should have failed with isError: {resp:?}",
            idx + 1
        );
    }

    // Verify course.json on disk was NOT overwritten by file_save({"path": 123}).
    let on_disk_text = std::fs::read_to_string(&course_path).expect("read course.json");
    let on_disk_course = Course::from_json(&on_disk_text).expect("parse course.json");
    assert_eq!(on_disk_course.title, "Initial Title");

    // Verify serve() rejects lines exceeding the 16 MiB cap.
    let mut big_line = vec![b'a'; 16 * 1024 * 1024 + 64];
    big_line.push(b'\n');
    let mut out = Vec::new();
    let err = crate::serve(std::io::Cursor::new(big_line), &mut out, &mut host)
        .expect_err("oversized MCP line must be rejected");
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m54_i15_mcp_rejects_conflicting_attach_and_course_flags() {
    use clap::Parser;
    let err = crate::Args::try_parse_from(["coursecraft-mcp", "--attach", "--course", "a.json"])
        .expect_err("--attach and --course must conflict");
    assert_eq!(err.kind(), clap::error::ErrorKind::ArgumentConflict);

    let err2 = crate::Args::try_parse_from(["coursecraft-mcp", "--attach", "--create", "Blank"])
        .expect_err("--attach and --create must conflict");
    assert_eq!(err2.kind(), clap::error::ErrorKind::ArgumentConflict);
}

#[test]
fn m54_i16_attached_editor_reports_control_json_parse_error() {
    use crate::McpBackend;

    let dir = std::env::temp_dir().join(format!(
        "coursecraft-mcp-m54-i16-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");

    // Missing control.json keeps the concise unreachable message.
    let mut editor = crate::AttachedEditor::new(dir.clone());
    let missing_err = editor
        .call("session.info", json!({}))
        .expect_err("missing control.json must error");
    assert!(
        missing_err.contains("CourseCraft isn't reachable"),
        "{missing_err}"
    );
    assert!(!missing_err.contains("control.json"), "{missing_err}");

    // Invalid control.json includes the underlying parse error detail.
    std::fs::write(dir.join("control.json"), b"{not valid json").expect("write bad control.json");
    let parse_err = editor
        .call("session.info", json!({}))
        .expect_err("corrupt control.json must error");
    assert!(
        parse_err.contains("control.json") && parse_err.contains("invalid JSON"),
        "expected control.json parse error detail, got: {parse_err}"
    );

    // Dangling symlink (where Path::exists() is false) still surfaces discovery detail.
    #[cfg(unix)]
    {
        let _ = std::fs::remove_file(dir.join("control.json"));
        std::os::unix::fs::symlink(dir.join("missing.json"), dir.join("control.json"))
            .expect("create dangling symlink");
        let symlink_err = editor
            .call("session.info", json!({}))
            .expect_err("dangling control.json symlink must error");
        assert!(
            symlink_err.contains("control.json") && symlink_err.contains("failed to read"),
            "expected dangling symlink error detail, got: {symlink_err}"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m93_t4_mcp_command_run_patches_state_frame() {
    let mut host = HeadlessHost::new(Session::blank("MCP State Frame"), None);
    let messages = vec![
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "command_run",
                "arguments": {
                    "id": "object.add",
                    "params": {
                        "slide": "slide1",
                        "id": "btn-mcp",
                        "kind": { "type": "button", "label": "Go" },
                        "frame": { "x": 40, "y": 40, "w": 120, "h": 40 }
                    }
                }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "command_run",
                "arguments": {
                    "id": "object.add_state",
                    "params": {
                        "slide": "slide1",
                        "object": "btn-mcp",
                        "state": { "name": "expanded" }
                    }
                }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "command_run",
                "arguments": {
                    "id": "object.patch_state",
                    "params": {
                        "slide": "slide1",
                        "object": "btn-mcp",
                        "name": "expanded",
                        "patch": { "frame": { "x": 80, "y": 70, "w": 260, "h": 100 } }
                    }
                }
            }
        }),
    ];

    let responses = run_mcp_exchange(&messages, &mut host);
    assert_eq!(responses.len(), 3);
    for res in &responses {
        let r = &res["result"];
        assert!(
            r["isError"].is_null() || r["isError"] == false,
            "unexpected MCP error: {res}"
        );
    }

    let (obj, _) = host
        .session
        .course
        .slide("slide1")
        .expect("slide1")
        .object("btn-mcp")
        .expect("btn-mcp");
    assert_eq!(
        obj.states[0].frame,
        Some(coursecraft_course::Rect {
            x: 80.0,
            y: 70.0,
            w: 260.0,
            h: 100.0,
        })
    );
}

#[test]
fn m105_s10_mcp_comments_list_export_and_import_feedback() {
    let mut host = HeadlessHost::new(Session::blank("Comments"), None);
    let header = "comment_id,reply_to,slide_id,slide,layer,x,y,time_ms,reviewer,date,comment,status,course_id,course_version";
    let feedback = format!(
        "{header}\n\
         c-mcp,,slide1,Slide 1: Welcome,,,,,Ana,2026-12-21T11:00:00Z,Imported note,open,,1\n"
    );

    let messages = vec![
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "import_feedback",
                "arguments": { "csv": feedback }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "comments_list",
                "arguments": { "status": "open" }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "comments_export",
                "arguments": {}
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "comments_list",
                "arguments": { "status": "done" }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "import_feedback",
                "arguments": {}
            }
        }),
    ];

    let responses = run_mcp_exchange(&messages, &mut host);
    assert_eq!(responses.len(), 5);
    for res in &responses[..3] {
        let r = &res["result"];
        assert!(
            r["isError"].is_null() || r["isError"] == false,
            "unexpected MCP error: {res}"
        );
    }
    let text = |i: usize| {
        responses[i]["result"]["content"][0]["text"]
            .as_str()
            .expect("text content")
            .to_owned()
    };

    let imported: Json = serde_json::from_str(&text(0)).expect("import summary json");
    assert_eq!(imported["new"], 1);
    assert_eq!(imported["rejected_count"], 0);

    let listed: Json = serde_json::from_str(&text(1)).expect("list json");
    assert_eq!(listed["count"], 1);
    assert_eq!(listed["comments"][0]["id"], "c-mcp");
    assert_eq!(listed["comments"][0]["status"], "open");
    assert_eq!(listed["comments"][0]["slide_deleted"], false);

    let exported: Json = serde_json::from_str(&text(2)).expect("export json");
    assert_eq!(exported["count"], 1);
    assert!(
        exported["csv"]
            .as_str()
            .is_some_and(|csv| csv.contains("Imported note")),
        "{exported}"
    );

    // A bad status and a missing csv are errors, not silent no-ops.
    assert_eq!(responses[3]["result"]["isError"], true);
    assert!(text(3).contains("status"), "{}", text(3));
    assert_eq!(responses[4]["result"]["isError"], true);
    assert!(text(4).contains("csv"), "{}", text(4));

    assert_eq!(host.session.course.comments.len(), 1);
}

/// Windows gives a program's main thread 1 MB of stack. `main_with_args`
/// must run its work on a thread with a full-sized stack (shared with the
/// CLI through `coursecraft_control::run_on_command_stack`), so calling it
/// from a 1 MB thread still works. With no mode argument it reports the
/// missing mode and fails without reading stdin.
#[test]
fn m108_s2_mcp_main_with_args_runs_from_a_thread_with_a_windows_sized_stack() {
    let code = std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(move || crate::main_with_args(["coursecraft-mcp"].map(std::ffi::OsString::from)))
        .expect("spawn caller")
        .join()
        .expect("caller does not panic");
    assert_eq!(
        format!("{code:?}"),
        format!("{:?}", std::process::ExitCode::FAILURE)
    );
}

/// M109 s10: the cut commands run through the MCP tools as in the editor.
/// The media-check course's audio clip loses [10000, 16000); putting
/// [12000, 14000) back leaves two removed parts.
#[test]
fn m109_s10_mcp_batch_restores_part_of_an_audio_cut() {
    let course = Course::from_json(include_str!("../../../examples/media-check/course.json"))
        .expect("media-check course");
    let mut host = HeadlessHost::new(Session::new(course), None);

    let messages = vec![json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "command_batch",
            "arguments": {
                "steps": [
                    { "id": "media.restore", "params": { "slide": "s-cut", "object": "acut", "start_ms": 12000, "end_ms": 14000 } },
                    { "id": "media.set_trim", "params": { "slide": "s-cut", "object": "vcut", "trim": { "start_ms": 1000, "end_ms": 29000 } } }
                ]
            }
        }
    })];

    let responses = run_mcp_exchange(&messages, &mut host);
    assert_eq!(responses.len(), 1);
    let res = &responses[0]["result"];
    assert!(
        res["isError"].is_null() || res["isError"] == false,
        "unexpected MCP error: {responses:?}"
    );

    let slide = host.session.course.play_slide("s-cut").expect("cut slide");
    let audio = slide.object("acut").expect("audio").0;
    match &audio.kind {
        coursecraft_course::ObjectKind::Audio { cuts, .. } => {
            let got: Vec<(u64, u64)> = cuts.iter().map(|cut| (cut.start_ms, cut.end_ms)).collect();
            assert_eq!(got, vec![(10_000, 12_000), (14_000, 16_000)]);
        }
        other => panic!("expected audio, got {other:?}"),
    }
    let video = slide.object("vcut").expect("video").0;
    match &video.kind {
        coursecraft_course::ObjectKind::Video { trim, .. } => {
            assert_eq!(
                trim.map(|t| (t.start_ms, t.end_ms)),
                Some((1000, Some(29_000)))
            );
        }
        other => panic!("expected video, got {other:?}"),
    }
}

/// M109 s10: validate over MCP names a cue point inside a removed part.
#[test]
fn m109_s10_mcp_validate_names_a_cue_inside_a_removed_part() {
    let text = r#"{"schema_version":1,"id":"cut-cue","title":"Cut cue","scenes":[{"id":"sc1","title":"Scene 1","slides":[{"id":"slide1","title":"Watch","objects":[{"id":"video1","kind":{"type":"video","src":"clip.mp4","trim":{"start_ms":0,"end_ms":30000},"cuts":[{"start_ms":10000,"end_ms":20000}],"cues":[{"id":"cue1","name":"Gone","at_ms":12000}]},"frame":{"x":80,"y":120,"w":640,"h":360}}]}]}]}"#;
    let course = Course::from_json(text).expect("course");
    let mut host = HeadlessHost::new(Session::new(course), None);

    let messages = vec![json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": "validate", "arguments": {} }
    })];

    let responses = run_mcp_exchange(&messages, &mut host);
    assert_eq!(responses.len(), 1);
    let res = &responses[0]["result"];
    assert!(
        res["isError"].is_null() || res["isError"] == false,
        "unexpected MCP error: {responses:?}"
    );
    let text = res["content"][0]["text"].as_str().expect("text content");
    assert!(text.contains("removed part"), "{text}");
    assert!(text.contains("cue1"), "{text}");
}

/// Hunt F: `course_report` over MCP is the same report the CLI prints, so a
/// clip with removed parts must appear in `media_cuts` and in the Markdown.
#[test]
fn huntm109_f_mcp_course_report_missing_media_cuts() {
    let text = r#"{"schema_version":1,"id":"cut-report","title":"Cut report","scenes":[{"id":"sc1","title":"Scene 1","slides":[{"id":"slide1","title":"Watch","duration_ms":30000,"objects":[{"id":"video1","kind":{"type":"video","src":"clip.mp4","trim":{"start_ms":0,"end_ms":30000},"cuts":[{"start_ms":10000,"end_ms":20000}]},"frame":{"x":80,"y":120,"w":640,"h":360}}]}]}]}"#;
    let course = Course::from_json(text).expect("course");
    let mut host = HeadlessHost::new(Session::new(course), None);

    let messages = vec![json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": "course_report", "arguments": { "test": false } }
    })];
    let responses = run_mcp_exchange(&messages, &mut host);
    assert_eq!(responses.len(), 1);
    let res = &responses[0]["result"];
    assert!(
        res["isError"].is_null() || res["isError"] == false,
        "unexpected MCP error: {responses:?}"
    );
    let content = res["content"][0]["text"].as_str().expect("text content");
    let report: Json = serde_json::from_str(content).expect("report JSON");
    assert!(
        report["media_cuts"]
            .as_array()
            .is_some_and(|cuts| cuts.len() == 1 && cuts[0]["removed_ms"] == 10000),
        "course_report JSON has no media_cuts: {report}"
    );
    let markdown = report["markdown"].as_str().expect("markdown");
    assert!(
        markdown.contains("Clips with removed parts"),
        "course_report Markdown omits the cuts section: {markdown}"
    );
}

#[test]
fn m110_s10_the_mcp_tools_apply_save_and_list_theme_packs() {
    let dir = std::env::temp_dir().join(format!("m110-s10-mcp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let mut host = coursecraft_control::HeadlessHost::new(
        coursecraft_engine::Session::new_course("Tidy benches"),
        None,
    )
    .with_allowed_roots(vec![dir.clone()]);
    let mut call = |name: &str, args: serde_json::Value| {
        crate::tools::call_tool(name, &args, &mut host).expect(name)
    };

    let listed = call("command_run", serde_json::json!({"id": "theme.pack_list"}));
    assert!(listed[0].to_string().contains("builtin:harbour"));
    call(
        "command_run",
        serde_json::json!({"id": "theme.apply_pack", "params": {"pack": "builtin:harbour"}}),
    );
    let course = dir.join("c.ccraft");
    call("file_save", serde_json::json!({ "path": course }));
    let saved = coursecraft_format::open_ccraft_file(&course).expect("open");
    assert!(!saved.course.fonts.is_empty());
    for face in &saved.course.fonts {
        assert!(saved.media.iter().any(|(name, _)| *name == face.src));
    }

    let look = dir.join("look.cctheme");
    call("theme_pack_save", serde_json::json!({ "path": look }));
    let pack = coursecraft_control::read_pack(look.to_str().expect("utf8")).expect("opens");
    assert_eq!(pack.description.name, "Tidy benches");
    assert!(!pack.media.is_empty());
}
