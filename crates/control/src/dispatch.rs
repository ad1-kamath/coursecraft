//! JSON-RPC 2.0 protocol dispatch for CourseCraft control channel.

use std::path::{Component, Path, PathBuf};

use base64::Engine as _;
use coursecraft_course::{Course, ObjectKind, Severity, Theme};
use serde_json::Value as Json;

use crate::host::{ControlHost, HostError};
use crate::theme_packs::{
    PackFiles, PackWords, expand_params, is_theme_command, save_pack, used_files, wanted_media,
};

pub const CODE_PARSE_ERROR: i32 = -32700;
pub const CODE_INVALID_REQUEST: i32 = -32600;
pub const CODE_METHOD_NOT_FOUND: i32 = -32601;
pub const CODE_INVALID_PARAMS: i32 = -32602;
pub const CODE_ENGINE_ERROR: i32 = -32000;
pub const CODE_UNAUTHORIZED: i32 = -32001;
pub const CODE_UNSAVED_CHANGES: i32 = -32002;
pub const CODE_FORBIDDEN: i32 = -32003;
pub const CODE_NOT_FOUND: i32 = -32004;

/// Check that a path the control channel is asked to write stays inside one
/// of `allowed_roots`.
///
/// The path must not be empty, hold a null byte or use `..`. The nearest
/// existing ancestor is resolved through links, the rest is added back, and the
/// result must lie under a resolved root. Returns the resolved path.
pub fn check_write_path(target: &Path, allowed_roots: &[PathBuf]) -> Result<PathBuf, String> {
    let shown = target.display();
    if target.as_os_str().is_empty() {
        return Err("empty path".to_owned());
    }
    if target.to_string_lossy().contains('\0') {
        return Err(format!("path '{shown}' has a null byte"));
    }
    if target
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(format!("path '{shown}' must not use '..'"));
    }
    let absolute = if target.is_absolute() {
        target.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("cannot read the current folder: {e}"))?
            .join(target)
    };

    let mut existing = absolute.as_path();
    let mut tail: Vec<&std::ffi::OsStr> = Vec::new();
    let mut resolved = loop {
        match std::fs::canonicalize(existing) {
            Ok(real) => break real,
            Err(e) => {
                // A link that cannot be resolved could still lead out of the roots.
                if std::fs::symlink_metadata(existing).is_ok() {
                    return Err(format!("cannot resolve '{}': {e}", existing.display()));
                }
                let (Some(name), Some(parent)) = (existing.file_name(), existing.parent()) else {
                    return Err(format!("cannot resolve path '{shown}'"));
                };
                tail.push(name);
                existing = parent;
            }
        }
    };
    resolved.extend(tail.into_iter().rev());

    let inside = allowed_roots
        .iter()
        .filter_map(|root| std::fs::canonicalize(root).ok())
        .any(|root| resolved.starts_with(root));
    if inside {
        Ok(resolved)
    } else {
        Err(format!(
            "path '{shown}' is outside the folders the control channel may write to"
        ))
    }
}

fn success(id: Json, result: Json) -> Json {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    })
}

fn error(id: Json, code: i32, message: &str) -> Json {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message,
        }
    })
}

fn optional_str_param<'a>(
    p_map: &'a serde_json::Map<String, Json>,
    key: &str,
    id: &Json,
) -> Result<Option<&'a str>, Json> {
    match p_map.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err(error(
            id.clone(),
            CODE_INVALID_PARAMS,
            &format!("{key} must be a string"),
        )),
    }
}

fn optional_bool_param(
    p_map: &serde_json::Map<String, Json>,
    key: &str,
    id: &Json,
) -> Result<Option<bool>, Json> {
    match p_map.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(error(
            id.clone(),
            CODE_INVALID_PARAMS,
            &format!("{key} must be a boolean"),
        )),
    }
}

fn optional_nullable_str_param(
    p_map: &serde_json::Map<String, Json>,
    key: &str,
    id: &Json,
) -> Result<Option<Option<String>>, Json> {
    match p_map.get(key) {
        None => Ok(None),
        Some(Json::Null) => Ok(Some(None)),
        Some(Json::String(s)) => Ok(Some(Some(s.clone()))),
        Some(_) => Err(error(
            id.clone(),
            CODE_INVALID_PARAMS,
            &format!("{key} must be a string or null"),
        )),
    }
}

fn optional_str_array_param(
    p_map: &serde_json::Map<String, Json>,
    key: &str,
    id: &Json,
) -> Result<Vec<String>, Json> {
    match p_map.get(key) {
        None | Some(Json::Null) => Ok(Vec::new()),
        Some(Json::Array(arr)) => {
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                let Some(s) = item.as_str() else {
                    return Err(error(
                        id.clone(),
                        CODE_INVALID_PARAMS,
                        &format!("{key} entries must be strings"),
                    ));
                };
                out.push(s.to_string());
            }
            Ok(out)
        }
        Some(_) => Err(error(
            id.clone(),
            CODE_INVALID_PARAMS,
            &format!("{key} must be an array of strings"),
        )),
    }
}

/// Pure method dispatch over a [`ControlHost`].
///
/// Handles JSON-RPC 2.0 framing, token authorization, method execution, and error code translation.
#[must_use]
pub fn dispatch(host: &mut dyn ControlHost, request: &Json, expected_token: &str) -> Json {
    let Some(obj) = request.as_object() else {
        return error(
            Json::Null,
            CODE_INVALID_REQUEST,
            "request must be a JSON object",
        );
    };

    let id = obj.get("id").cloned().unwrap_or(Json::Null);

    let is_jsonrpc_2 = obj
        .get("jsonrpc")
        .and_then(Json::as_str)
        .is_some_and(|v| v == "2.0");
    if !is_jsonrpc_2 {
        return error(
            id,
            CODE_INVALID_REQUEST,
            "missing or invalid jsonrpc version",
        );
    }

    let Some(method) = obj.get("method").and_then(Json::as_str) else {
        return error(id, CODE_INVALID_REQUEST, "missing method name");
    };

    let params = obj.get("params");

    // Token authorization
    if !expected_token.is_empty() {
        let token = params
            .and_then(Json::as_object)
            .and_then(|p| p.get("token"))
            .and_then(Json::as_str);
        if token != Some(expected_token) {
            return error(id, CODE_UNAUTHORIZED, "unauthorized");
        }
    }

    let empty_params = serde_json::Map::new();
    let p_map = params.and_then(Json::as_object).unwrap_or(&empty_params);

    match method {
        "commands.list" => {
            let list = host.commands();
            match serde_json::to_value(list) {
                Ok(v) => success(id, v),
                Err(e) => error(id, CODE_ENGINE_ERROR, &e.to_string()),
            }
        }

        "command.run" => {
            let Some(cmd_id) = p_map.get("id").and_then(Json::as_str) else {
                return error(id, CODE_INVALID_PARAMS, "missing command id");
            };
            let mut cmd_params = p_map
                .get("params")
                .cloned()
                .unwrap_or_else(|| serde_json::json!({}));
            {
                let mut cache = std::collections::HashMap::new();
                let course = host.course().clone();
                fill_media_params(host, &course, cmd_id, &mut cmd_params, &mut cache);
            }
            let added = match fill_theme_params(host, cmd_id, &mut cmd_params, &[]) {
                Ok(added) => added,
                Err(msg) => return error(id, CODE_INVALID_PARAMS, &msg),
            };
            match host.run(cmd_id, &cmd_params) {
                Ok(res) => {
                    let used = used_files(host.course(), added);
                    host.add_media(used);
                    success(id, res)
                }
                Err(e) => match e {
                    HostError::Engine(msg) => error(id, CODE_ENGINE_ERROR, &msg),
                    HostError::BadParams(msg) => error(id, CODE_INVALID_PARAMS, &msg),
                    HostError::NotFound(msg) => error(id, CODE_NOT_FOUND, &msg),
                    other => error(id, CODE_ENGINE_ERROR, &other.to_string()),
                },
            }
        }

        "command.batch" => handle_command_batch(host, p_map, &id),

        "course.get" => {
            let course = host.course();
            let pointer = match optional_str_param(p_map, "pointer", &id) {
                Ok(p) => p,
                Err(e) => return e,
            };
            if let Some(ptr) = pointer.filter(|p| !p.is_empty()) {
                let normalized_ptr = if ptr.starts_with('/') {
                    ptr.to_string()
                } else {
                    format!("/{ptr}")
                };
                match course_pointer_value(course, &normalized_ptr) {
                    Ok(Some(val)) => success(id, val),
                    Ok(None) => error(id, CODE_NOT_FOUND, &format!("pointer not found: {ptr}")),
                    Err(e) => error(id, CODE_ENGINE_ERROR, &e.to_string()),
                }
            } else {
                match serde_json::to_value(course) {
                    Ok(v) => success(id, v),
                    Err(e) => error(id, CODE_ENGINE_ERROR, &e.to_string()),
                }
            }
        }

        "course.validate" => dispatch_course_validate(id, host),

        "course.prove" => dispatch_course_prove(id, host.course(), p_map),
        "course.report" => dispatch_course_report(id, host, p_map),

        "pack.save" => dispatch_pack_save(id, host, p_map),

        "comments.list" => dispatch_comments_list(id, host.course(), p_map),
        "comments.export" => match host.run("comments.export_csv", &serde_json::json!({})) {
            Ok(res) => success(id, res),
            Err(e) => match e {
                HostError::Engine(msg) => error(id, CODE_ENGINE_ERROR, &msg),
                HostError::BadParams(msg) => error(id, CODE_INVALID_PARAMS, &msg),
                HostError::NotFound(msg) => error(id, CODE_NOT_FOUND, &msg),
                other => error(id, CODE_ENGINE_ERROR, &other.to_string()),
            },
        },
        "comments.import" => dispatch_comments_import(id, host, p_map),

        "selection.get" => {
            let sel = host.selection();
            match serde_json::to_value(sel) {
                Ok(v) => success(id, v),
                Err(e) => error(id, CODE_ENGINE_ERROR, &e.to_string()),
            }
        }

        "selection.set" => {
            let slide = match optional_str_param(p_map, "slide", &id) {
                Ok(s) => s.map(str::to_string),
                Err(e) => return e,
            };
            let layer = match optional_nullable_str_param(p_map, "layer", &id) {
                Ok(l) => l,
                Err(e) => return e,
            };
            let object = match optional_nullable_str_param(p_map, "object", &id) {
                Ok(o) => o,
                Err(e) => return e,
            };

            match host.set_selection(slide, layer, object) {
                Ok(sel) => match serde_json::to_value(sel) {
                    Ok(v) => success(id, v),
                    Err(e) => error(id, CODE_ENGINE_ERROR, &e.to_string()),
                },
                Err(e) => match e {
                    HostError::NotFound(msg) => error(id, CODE_NOT_FOUND, &msg),
                    HostError::BadParams(msg) => error(id, CODE_INVALID_PARAMS, &msg),
                    other => error(id, CODE_ENGINE_ERROR, &other.to_string()),
                },
            }
        }

        "preview.run_inputs" => dispatch_preview_run_inputs(id, host, p_map),

        "file.save" => {
            let path_str = match optional_str_param(p_map, "path", &id) {
                Ok(p) => p,
                Err(e) => return e,
            };
            let path_opt = path_str.map(Path::new);
            if let Some(target) = path_opt
                && let Err(msg) = check_write_path(target, &host.allowed_write_roots())
            {
                return error(id, CODE_FORBIDDEN, &msg);
            }
            match host.save(path_opt) {
                Ok(saved_path) => success(
                    id,
                    serde_json::json!({ "path": saved_path.to_string_lossy().to_string() }),
                ),
                Err(e) => match e {
                    HostError::BadParams(msg) => error(id, CODE_INVALID_PARAMS, &msg),
                    HostError::Io(msg) | HostError::Engine(msg) => {
                        error(id, CODE_ENGINE_ERROR, &msg)
                    }
                    other => error(id, CODE_ENGINE_ERROR, &other.to_string()),
                },
            }
        }

        "file.open" => {
            let Some(path_str) = p_map.get("path").and_then(Json::as_str) else {
                return error(id, CODE_INVALID_PARAMS, "missing file path");
            };
            let force = match optional_bool_param(p_map, "force", &id) {
                Ok(f) => f.unwrap_or(false),
                Err(e) => return e,
            };

            match host.open(Path::new(path_str), force) {
                Ok(title) => success(id, serde_json::json!({ "title": title })),
                Err(HostError::UnsavedChanges) => {
                    error(id, CODE_UNSAVED_CHANGES, "unsaved changes")
                }
                Err(HostError::NotFound(msg)) => error(id, CODE_NOT_FOUND, &msg),
                Err(other) => error(id, CODE_ENGINE_ERROR, &other.to_string()),
            }
        }

        "session.info" => {
            let info = host.info();
            match serde_json::to_value(info) {
                Ok(v) => success(id, v),
                Err(e) => error(id, CODE_ENGINE_ERROR, &e.to_string()),
            }
        }

        "edit.undo" => match host.undo() {
            Ok(rev) => success(id, serde_json::json!({ "revision": rev })),
            Err(e) => error(id, CODE_ENGINE_ERROR, &e.to_string()),
        },

        "edit.redo" => match host.redo() {
            Ok(rev) => success(id, serde_json::json!({ "revision": rev })),
            Err(e) => error(id, CODE_ENGINE_ERROR, &e.to_string()),
        },

        "render.slide" => handle_render_slide(host, p_map, &id),

        _ => error(id, CODE_METHOD_NOT_FOUND, "method not found"),
    }
}

/// Real file lengths for the clips with removed parts, probed once per
/// file through the publish helper; zero or unreadable is unknown.
fn host_file_lengths(
    host: &dyn ControlHost,
    course: &Course,
) -> std::collections::HashMap<String, Option<u64>> {
    let mut srcs: std::collections::BTreeMap<String, bool> = std::collections::BTreeMap::new();
    let slides = course
        .slides()
        .chain(course.masters.iter())
        .chain(course.banks.iter().flat_map(|bank| bank.slides.iter()));
    for slide in slides {
        let objects = slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()));
        for object in objects {
            let (src, video, cuts) = match &object.kind {
                ObjectKind::Audio { src, cuts, .. } => (src, false, cuts),
                ObjectKind::Video { src, cuts, .. } => (src, true, cuts),
                _ => continue,
            };
            if !cuts.is_empty() {
                srcs.entry(src.clone()).or_insert(video);
            }
        }
    }
    srcs.into_iter()
        .map(|(src, video)| (src.clone(), probe_host_src(host, &src, video)))
        .collect()
}

fn probe_host_src(host: &dyn ControlHost, src: &str, video: bool) -> Option<u64> {
    match host.media().get(src) {
        coursecraft_render::MediaFetch::Ready(bytes) => {
            coursecraft_publish::probe_media_ms(src, &bytes, video)
                .or_else(|| coursecraft_publish::probe_media_ms_any(src, &bytes))
        }
        _ => None,
    }
}

fn find_clip_src(course: &Course, slide_id: &str, object_id: &str) -> Option<(String, bool)> {
    let slides = course
        .slides()
        .chain(course.masters.iter())
        .chain(course.banks.iter().flat_map(|bank| bank.slides.iter()));
    for slide in slides {
        if slide.id != slide_id {
            continue;
        }
        let objects = slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()));
        for object in objects {
            if object.id != object_id {
                continue;
            }
            return match &object.kind {
                ObjectKind::Audio { src, .. } => Some((src.clone(), false)),
                ObjectKind::Video { src, .. } => Some((src.clone(), true)),
                _ => None,
            };
        }
    }
    None
}

/// Fill `file_duration_ms` for a `media.*` command from the real file
/// when the caller left it out; each file is probed once per call.
fn fill_media_params(
    host: &dyn ControlHost,
    course: &Course,
    command: &str,
    params: &mut Json,
    cache: &mut std::collections::HashMap<String, Option<u64>>,
) {
    if !command.starts_with("media.") {
        return;
    }
    let Some(map) = params.as_object_mut() else {
        return;
    };
    if map.get("file_duration_ms").is_some_and(|v| !v.is_null()) {
        return;
    }
    let located = if command == "media.fit_to_file" {
        map.get("src")
            .and_then(Json::as_str)
            .map(|src| (src.to_owned(), false))
    } else {
        let slide = map.get("slide").and_then(Json::as_str).map(str::to_owned);
        let object = map.get("object").and_then(Json::as_str).map(str::to_owned);
        match (slide, object) {
            (Some(slide), Some(object)) => find_clip_src(course, &slide, &object),
            _ => None,
        }
    };
    let Some((src, video)) = located else {
        return;
    };
    let length = match cache.get(&src) {
        Some(cached) => *cached,
        None => {
            let probed = probe_host_src(host, &src, video);
            cache.insert(src.clone(), probed);
            probed
        }
    };
    if let Some(file_ms) = length
        && let Some(map) = params.as_object_mut()
    {
        map.insert("file_duration_ms".to_owned(), Json::Number(file_ms.into()));
    }
}

/// The host's media files among `names`.
fn fetch_media(
    host: &dyn ControlHost,
    names: &std::collections::BTreeSet<String>,
) -> Vec<(String, std::sync::Arc<[u8]>)> {
    names
        .iter()
        .filter_map(|name| match host.media().get(name) {
            coursecraft_render::MediaFetch::Ready(bytes) => Some((name.clone(), bytes)),
            _ => None,
        })
        .collect()
}

/// [`expand_params`] with the host's media, and the files `earlier` steps add.
fn fill_theme_params(
    host: &dyn ControlHost,
    command: &str,
    params: &mut Json,
    earlier: &[(String, Vec<u8>)],
) -> Result<PackFiles, String> {
    if !is_theme_command(command) {
        return Ok(Vec::new());
    }
    let held = fetch_media(host, &wanted_media(host.course(), Some(params)));
    let media: Vec<(&str, &[u8])> = held
        .iter()
        .map(|(name, bytes)| (name.as_str(), &bytes[..]))
        .chain(earlier.iter().map(|(n, b)| (n.as_str(), b.as_slice())))
        .collect();
    expand_params(command, params, host.course(), &media)
}

/// `pack.save`: the course's look as a theme pack file.
fn dispatch_pack_save(
    id: Json,
    host: &dyn ControlHost,
    p_map: &serde_json::Map<String, Json>,
) -> Json {
    let mut words = PackWords::default();
    for (key, slot) in [
        ("name", &mut words.name),
        ("author", &mut words.author),
        ("licence", &mut words.licence),
        ("description", &mut words.description),
    ] {
        match optional_str_param(p_map, key, &id) {
            Ok(value) => *slot = value.map(str::to_owned),
            Err(e) => return e,
        }
    }
    let Some(path) = p_map.get("path").and_then(Json::as_str) else {
        return error(id, CODE_INVALID_PARAMS, "missing file path");
    };
    let target = Path::new(path);
    if let Err(msg) = check_write_path(target, &host.allowed_write_roots()) {
        return error(id, CODE_FORBIDDEN, &msg);
    }
    let held = fetch_media(host, &wanted_media(host.course(), None));
    let media: Vec<(&str, &[u8])> = held
        .iter()
        .map(|(name, bytes)| (name.as_str(), &bytes[..]))
        .collect();
    match save_pack(host.course(), &media, &words, target) {
        Ok(saved) => success(
            id,
            serde_json::json!({
                "path": path,
                "id": saved.id,
                "name": saved.name,
                "left_out": saved.left_out,
                "standard_designs": saved.standard_designs,
            }),
        ),
        Err(msg) => error(id, CODE_ENGINE_ERROR, &msg),
    }
}

fn handle_command_batch(
    host: &mut dyn ControlHost,
    p_map: &serde_json::Map<String, Json>,
    id: &Json,
) -> Json {
    let Some(steps_val) = p_map.get("steps").and_then(Json::as_array) else {
        return error(id.clone(), CODE_INVALID_PARAMS, "missing steps array");
    };
    let mut steps = Vec::with_capacity(steps_val.len());
    for (idx, step) in steps_val.iter().enumerate() {
        let Some(step_obj) = step.as_object() else {
            return error(
                id.clone(),
                CODE_INVALID_PARAMS,
                &format!("step {idx} must be an object"),
            );
        };
        let cmd_id = step_obj
            .get("id")
            .or_else(|| step_obj.get("command"))
            .and_then(Json::as_str);
        let Some(cmd_id) = cmd_id else {
            return error(
                id.clone(),
                CODE_INVALID_PARAMS,
                &format!("step {idx} missing id/command"),
            );
        };
        let cmd_params = step_obj
            .get("params")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({}));
        steps.push((cmd_id.to_string(), cmd_params));
    }
    {
        let mut cache = std::collections::HashMap::new();
        let course = host.course().clone();
        for (cmd_id, params) in &mut steps {
            fill_media_params(host, &course, cmd_id, params, &mut cache);
        }
    }

    let mut added: PackFiles = Vec::new();
    for (cmd_id, params) in &mut steps {
        match fill_theme_params(host, cmd_id, params, &added) {
            Ok(files) => added.extend(files),
            Err(msg) => return error(id.clone(), CODE_INVALID_PARAMS, &msg),
        }
    }

    match host.batch(&steps) {
        Ok(results) => {
            let used = used_files(host.course(), added);
            host.add_media(used);
            success(id.clone(), Json::Array(results))
        }
        Err(e) => match e {
            HostError::Engine(msg) => error(id.clone(), CODE_ENGINE_ERROR, &msg),
            HostError::BadParams(msg) => error(id.clone(), CODE_INVALID_PARAMS, &msg),
            HostError::NotFound(msg) => error(id.clone(), CODE_NOT_FOUND, &msg),
            other => error(id.clone(), CODE_ENGINE_ERROR, &other.to_string()),
        },
    }
}

fn handle_render_slide(
    host: &mut dyn ControlHost,
    p_map: &serde_json::Map<String, Json>,
    id: &Json,
) -> Json {
    let slide_id = match optional_str_param(p_map, "slide", id) {
        Ok(Some(s)) => s.to_string(),
        Ok(None) => host.selection().slide,
        Err(e) => return e,
    };

    if slide_id.is_empty() {
        return error(id.clone(), CODE_INVALID_PARAMS, "missing or empty slide id");
    }

    let slide_title = host
        .course()
        .slide(&slide_id)
        .map(|s| s.title.clone())
        .unwrap_or_default();

    let width = match p_map.get("width") {
        None | Some(Json::Null) => coursecraft_render::DEFAULT_RENDER_WIDTH,
        Some(w_val) => {
            let Some(w) = w_val.as_u64() else {
                return error(id.clone(), CODE_INVALID_PARAMS, "width must be an integer");
            };
            if w > 4096 {
                return error(id.clone(), CODE_INVALID_PARAMS, "width cannot exceed 4096");
            }
            w as u32
        }
    };

    let mode = match optional_str_param(p_map, "mode", id) {
        Ok(Some("authoring")) | Ok(None) => coursecraft_render::RenderMode::Authoring,
        Ok(Some("player")) => coursecraft_render::RenderMode::Player,
        Ok(Some(other)) => {
            return error(
                id.clone(),
                CODE_INVALID_PARAMS,
                &format!("unknown mode '{other}'; expected 'authoring' or 'player'"),
            );
        }
        Err(e) => return e,
    };

    let layers = match optional_str_array_param(p_map, "layers", id) {
        Ok(l) => l,
        Err(e) => return e,
    };

    let at_ms = match p_map.get("at_ms") {
        None | Some(Json::Null) => None,
        Some(v) => {
            let Some(ms) = v.as_u64().and_then(|n| u32::try_from(n).ok()) else {
                return error(
                    id.clone(),
                    CODE_INVALID_PARAMS,
                    "at_ms must be a non-negative 32-bit integer",
                );
            };
            Some(ms)
        }
    };

    let path_opt = match optional_str_param(p_map, "path", id) {
        Ok(p) => p,
        Err(e) => return e,
    };

    let opts = coursecraft_render::RenderOptions {
        width,
        mode,
        layers,
        at_ms,
    };

    let img = match coursecraft_render::render_slide_rgba(
        host.course(),
        &slide_id,
        &opts,
        host.media(),
    ) {
        Ok(img) => img,
        Err(coursecraft_render::RenderError::SlideNotFound(msg)) => {
            return error(
                id.clone(),
                CODE_NOT_FOUND,
                &format!("slide not found: {msg}"),
            );
        }
        Err(coursecraft_render::RenderError::NotPlayable(issues)) => {
            return error(
                id.clone(),
                CODE_ENGINE_ERROR,
                &format!("course is not playable: {}", issues.join("; ")),
            );
        }
        Err(e) => return error(id.clone(), CODE_ENGINE_ERROR, &e.to_string()),
    };

    let png_bytes = match coursecraft_render::encode_png(&img) {
        Ok(bytes) => bytes,
        Err(e) => return error(id.clone(), CODE_ENGINE_ERROR, &e.to_string()),
    };

    if let Some(target_path) = path_opt {
        if let Err(msg) = check_write_path(Path::new(target_path), &host.allowed_write_roots()) {
            return error(id.clone(), CODE_FORBIDDEN, &msg);
        }
        if let Err(e) = std::fs::write(target_path, &png_bytes) {
            return error(
                id.clone(),
                CODE_ENGINE_ERROR,
                &format!("failed to write PNG to '{target_path}': {e}"),
            );
        }
        success(
            id.clone(),
            serde_json::json!({
                "width": img.width,
                "height": img.height,
                "path": target_path,
                "title": slide_title,
            }),
        )
    } else {
        let png_base64 = encode_base64(&png_bytes);
        success(
            id.clone(),
            serde_json::json!({
                "width": img.width,
                "height": img.height,
                "png_base64": png_base64,
                "title": slide_title,
            }),
        )
    }
}

/// Standard RFC 4648 base64 encoding.
#[must_use]
pub fn encode_base64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn split_pointer_head(ptr: &str) -> (&str, &str) {
    let rest = ptr.strip_prefix('/').unwrap_or(ptr);
    match rest.find('/') {
        Some(pos) => (&rest[..pos], &rest[pos..]),
        None => (rest, ""),
    }
}

fn parse_pointer_index(seg: &str) -> Option<usize> {
    if seg == "0"
        || (!seg.is_empty() && !seg.starts_with('0') && seg.bytes().all(|b| b.is_ascii_digit()))
    {
        seg.parse::<usize>().ok()
    } else {
        None
    }
}

fn serialize_pointer_tail<T: serde::Serialize>(
    node: &T,
    tail: &str,
) -> Result<Option<Json>, serde_json::Error> {
    let val = serde_json::to_value(node)?;
    if tail.is_empty() {
        Ok(Some(val))
    } else {
        Ok(val.pointer(tail).cloned())
    }
}

fn slice_pointer<T: serde::Serialize>(
    items: &[T],
    tail: &str,
    skip_if_empty: bool,
) -> Result<Option<Json>, serde_json::Error> {
    if skip_if_empty && items.is_empty() {
        return Ok(None);
    }
    if tail.is_empty() {
        return serde_json::to_value(items).map(Some);
    }
    let (idx_seg, rest) = split_pointer_head(tail);
    let Some(item) = parse_pointer_index(idx_seg).and_then(|i| items.get(i)) else {
        return Ok(None);
    };
    serialize_pointer_tail(item, rest)
}

/// Resolve a non-empty JSON pointer against `course`, serializing only the
/// addressed subtree for known top-level paths.
fn course_pointer_value(course: &Course, ptr: &str) -> Result<Option<Json>, serde_json::Error> {
    let (head, tail) = split_pointer_head(ptr);
    match head {
        "schema_version" => serialize_pointer_tail(&course.schema_version, tail),
        "id" => serialize_pointer_tail(&course.id, tail),
        "title" => serialize_pointer_tail(&course.title, tail),
        "slide_size" => serialize_pointer_tail(&course.slide_size, tail),
        "variables" => slice_pointer(&course.variables, tail, true),
        "scenes" => {
            if tail.is_empty() {
                return serde_json::to_value(&course.scenes).map(Some);
            }
            let (idx_seg, rest) = split_pointer_head(tail);
            let Some(scene) = parse_pointer_index(idx_seg).and_then(|i| course.scenes.get(i))
            else {
                return Ok(None);
            };
            if let Some(after_slides) = rest.strip_prefix("/slides")
                && (after_slides.is_empty() || after_slides.starts_with('/'))
            {
                return slice_pointer(&scene.slides, after_slides, false);
            }
            serialize_pointer_tail(scene, rest)
        }
        "masters" => slice_pointer(&course.masters, tail, true),
        "feedback_layouts" => match &course.feedback_layouts {
            Some(fl) => serialize_pointer_tail(fl, tail),
            None => Ok(None),
        },
        "templates" => slice_pointer(&course.templates, tail, true),
        "banks" => slice_pointer(&course.banks, tail, true),
        "start_slide" => match &course.start_slide {
            Some(s) => serialize_pointer_tail(s, tail),
            None => Ok(None),
        },
        "quiz" => match &course.quiz {
            Some(q) => serialize_pointer_tail(q, tail),
            None => Ok(None),
        },
        "tracking" => {
            if course.tracking.is_default() {
                Ok(None)
            } else {
                serialize_pointer_tail(&course.tracking, tail)
            }
        }
        "player" => serialize_pointer_tail(&course.player, tail),
        "theme" => {
            if course.theme == Theme::default() {
                Ok(None)
            } else {
                serialize_pointer_tail(&course.theme, tail)
            }
        }
        "language" => match &course.language {
            Some(l) => serialize_pointer_tail(l, tail),
            None => Ok(None),
        },
        "strings" => {
            if course.strings.is_empty() {
                Ok(None)
            } else {
                serialize_pointer_tail(&course.strings, tail)
            }
        }
        "fonts" => slice_pointer(&course.fonts, tail, true),
        "background_audio" => match &course.background_audio {
            Some(a) => serialize_pointer_tail(a, tail),
            None => Ok(None),
        },
        "comments" => slice_pointer(&course.comments, tail, true),
        "text_styles" => slice_pointer(&course.text_styles, tail, true),
        "resources" => slice_pointer(&course.resources, tail, true),
        "glossary" => slice_pointer(&course.glossary, tail, true),
        "editor" => {
            if course.editor.is_default() {
                Ok(None)
            } else {
                serialize_pointer_tail(&course.editor, tail)
            }
        }
        _ => Ok(None),
    }
}

#[test]
#[allow(clippy::unwrap_used)]
fn m104_s4_validation_uses_installed_faces() {
    struct Fake;
    impl coursecraft_render::SystemFontProvider for Fake {
        fn load_face(
            &self,
            _: &str,
            _: coursecraft_course::FontStyle,
        ) -> Option<(
            coursecraft_course::FontStyle,
            coursecraft_render::SystemFontData,
        )> {
            None
        }

        fn covers_char(&self, ch: char, _: Option<&str>) -> bool {
            ch == 'ƀ'
        }
    }
    let mut course =
        Course::from_json(include_str!("../../../examples/hello-course/course.json")).unwrap();
    course.title = "ƀƃ".into();
    let output = validate_with_fonts(
        Json::Null,
        &course,
        Some(&Fake),
        &std::collections::HashMap::new(),
    )
    .to_string();
    assert!(
        output.contains("U+0183") && !output.contains("U+0180"),
        "{output}"
    );
}

/// The cut notes as the CLI prints them: an error or warning line for a
/// clip that needs one, then the clip's own line.
fn summary_notes(summaries: &[coursecraft_engine::course_report::MediaCutSummary]) -> Vec<String> {
    let mut notes = Vec::new();
    for summary in summaries {
        if let Some(error) = &summary.error {
            notes.push(format!("error: {} — {}", summary.path, error));
        }
        if let Some(warning) = &summary.warning {
            notes.push(format!("warning: {} — {}", summary.path, warning));
        }
        notes.push(summary.line());
    }
    notes
}

fn dispatch_course_validate(id: Json, host: &dyn ControlHost) -> Json {
    #[cfg(not(target_arch = "wasm32"))]
    let provider = Some(coursecraft_render::IndexFontProvider::desktop()
        as &dyn coursecraft_render::SystemFontProvider);
    #[cfg(target_arch = "wasm32")]
    let provider = None;
    let course = host.course();
    let lengths = host_file_lengths(host, course);
    validate_with_fonts(id, course, provider, &lengths)
}

fn validate_with_fonts(
    id: Json,
    course: &Course,
    provider: Option<&dyn coursecraft_render::SystemFontProvider>,
    file_lengths: &std::collections::HashMap<String, Option<u64>>,
) -> Json {
    let issues = course.validate();
    let mut issues_json: Vec<Json> = issues
        .into_iter()
        .map(|i| {
            serde_json::json!({
                "severity": match i.severity {
                    Severity::Error => "error",
                    Severity::Warning => "warning",
                    Severity::Note => "note",
                },
                "path": i.path,
                "message": i.message,
                "objects": i.objects,
            })
        })
        .collect();
    for u in coursecraft_render::undrawable_chars_with_provider(course, provider) {
        let place = match (&u.slide, &u.object) {
            (Some(s), Some(o)) => format!("/slides/{s}/objects/{o}"),
            (Some(s), None) => format!("/slides/{s}"),
            (None, Some(o)) if o.starts_with("strings/") => format!("/{o}"),
            _ => "/title".to_owned(),
        };
        issues_json.push(serde_json::json!({
            "severity": "warning",
            "path": place,
            "message": format!(
                "no bundled font can draw U+{:04X} ({}); it shows as an empty box unless the font is embedded",
                u.ch as u32, u.ch
            ),
        }));
    }
    // Clips with removed parts travel in a separate field, as the CLI
    // prints them as notes beside the issues. A course without cuts
    // keeps the plain issues array, unchanged.
    let summaries = coursecraft_engine::course_report::media_cut_summaries(course, file_lengths);
    if summaries.is_empty() {
        return success(id, Json::Array(issues_json));
    }
    let notes = summary_notes(&summaries);
    let media_cuts = serde_json::to_value(&summaries).unwrap_or(Json::Null);
    success(
        id,
        serde_json::json!({
            "issues": issues_json,
            "media_cuts": media_cuts,
            "notes": notes,
        }),
    )
}

fn dispatch_preview_run_inputs(
    id: Json,
    host: &dyn ControlHost,
    p_map: &serde_json::Map<String, Json>,
) -> Json {
    let Some(inputs_val) = p_map.get("inputs") else {
        return error(id, CODE_INVALID_PARAMS, "missing inputs array");
    };
    let inputs: Vec<coursecraft_logic::Input> = match serde_json::from_value(inputs_val.clone()) {
        Ok(inputs) => inputs,
        Err(e) => {
            return error(id, CODE_INVALID_PARAMS, &format!("invalid inputs: {e}"));
        }
    };
    let start_slide = match optional_str_param(p_map, "start_slide", &id) {
        Ok(s) => s,
        Err(e) => return e,
    };
    let seed = match p_map.get("seed") {
        None | Some(Json::Null) => None,
        Some(v) => match v.as_u64().filter(|&n| u32::try_from(n).is_ok()) {
            Some(s) => Some(s),
            None => {
                return error(
                    id,
                    CODE_INVALID_PARAMS,
                    "seed must be a non-negative 32-bit integer",
                );
            }
        },
    };

    match host.preview_inputs_with_seed(&inputs, start_slide, seed) {
        Ok(effects) => match serde_json::to_value(effects) {
            Ok(effects_val) => {
                let mut result = serde_json::json!({ "effects": effects_val });
                let course = host.course();
                let lengths = host_file_lengths(host, course);
                let summaries =
                    coursecraft_engine::course_report::media_cut_summaries(course, &lengths);
                if !summaries.is_empty()
                    && let Some(object) = result.as_object_mut()
                {
                    object.insert(
                        "media_cuts".to_owned(),
                        serde_json::to_value(&summaries).unwrap_or(Json::Null),
                    );
                    object.insert(
                        "notes".to_owned(),
                        Json::Array(
                            summary_notes(&summaries)
                                .into_iter()
                                .map(Json::String)
                                .collect(),
                        ),
                    );
                }
                success(id, result)
            }
            Err(e) => error(id, CODE_ENGINE_ERROR, &e.to_string()),
        },
        Err(e) => error(id, CODE_ENGINE_ERROR, &e.to_string()),
    }
}

fn dispatch_course_prove(id: Json, course: &Course, p_map: &serde_json::Map<String, Json>) -> Json {
    use coursecraft_engine::autopilot::prove_course;

    let opts = match prove_options(course, p_map) {
        Ok(opts) => opts,
        Err(msg) => return error(id, CODE_INVALID_PARAMS, &msg),
    };
    match prove_course(course, opts) {
        Ok(report) => match serde_json::to_value(&report) {
            Ok(mut val) => {
                if let Some(obj) = val.as_object_mut() {
                    obj.insert(
                        "plain_summary".to_owned(),
                        Json::String(report.plain_summary()),
                    );
                }
                success(id, val)
            }
            Err(e) => error(id, CODE_ENGINE_ERROR, &e.to_string()),
        },
        Err(msg) => error(id, CODE_ENGINE_ERROR, &msg),
    }
}

/// `course.report {"standard"?, "seeds"?, "test"?, "view"?}`: the course
/// report as JSON, plus its Markdown under `markdown`. `test: false` skips
/// Test course; `view` is `"issue"` (default) or `"slide"`.
fn dispatch_course_report(
    id: Json,
    host: &dyn ControlHost,
    p_map: &serde_json::Map<String, Json>,
) -> Json {
    use coursecraft_engine::autopilot::prove_course;
    use coursecraft_engine::course_report::{ReportView, course_report_with_file_lengths};

    let course = host.course();
    let lengths = host_file_lengths(host, course);

    let opts = match prove_options(course, p_map) {
        Ok(opts) => opts,
        Err(msg) => return error(id, CODE_INVALID_PARAMS, &msg),
    };
    let run_test = match p_map.get("test") {
        None | Some(Json::Null) => true,
        Some(Json::Bool(b)) => *b,
        Some(_) => return error(id, CODE_INVALID_PARAMS, "test must be true or false"),
    };
    let view = match p_map.get("view").map(|v| v.as_str()) {
        None | Some(Some("issue")) => ReportView::ByIssue,
        Some(Some("slide")) => ReportView::BySlide,
        Some(_) => {
            return error(
                id,
                CODE_INVALID_PARAMS,
                "view must be \"issue\" or \"slide\"",
            );
        }
    };
    let report = if run_test {
        match prove_course(course, opts) {
            Ok(run) => course_report_with_file_lengths(course, opts.standard, Some(&run), &lengths),
            Err(reason) => course_report_with_file_lengths(course, opts.standard, None, &lengths)
                .with_test_error(reason),
        }
    } else {
        course_report_with_file_lengths(course, opts.standard, None, &lengths)
    };
    match serde_json::to_value(&report) {
        Ok(mut val) => {
            if let Some(obj) = val.as_object_mut() {
                obj.insert(
                    "ready_to_publish".to_owned(),
                    Json::Bool(report.ready_to_publish()),
                );
                obj.insert(
                    "markdown".to_owned(),
                    Json::String(report.to_markdown(view)),
                );
            }
            success(id, val)
        }
        Err(e) => error(id, CODE_ENGINE_ERROR, &e.to_string()),
    }
}

/// `comments.list {"status"?}`: the course's review comments as JSON, with
/// every field present (the stored form omits defaults such as an open
/// status) plus each comment's slide label and deleted-slide flag. The
/// filter is `open`, `fixed`, or `won't fix`; anything else is refused.
fn dispatch_comments_list(
    id: Json,
    course: &Course,
    p_map: &serde_json::Map<String, Json>,
) -> Json {
    use coursecraft_course::CommentStatus;

    let filter = match optional_str_param(p_map, "status", &id) {
        Ok(None) => None,
        Ok(Some(text)) => {
            if text.trim().is_empty() {
                return error(
                    id.clone(),
                    CODE_INVALID_PARAMS,
                    "status must not be empty; expected open, fixed, or won't fix",
                );
            }
            match CommentStatus::parse(text) {
                Some(status) => Some(status),
                None => {
                    return error(
                        id.clone(),
                        CODE_INVALID_PARAMS,
                        &format!("unknown status '{text}'; expected open, fixed, or won't fix"),
                    );
                }
            }
        }
        Err(e) => return e,
    };
    let comments: Vec<Json> = course
        .comments
        .iter()
        .filter(|comment| filter.is_none_or(|want| comment.status == want))
        .map(|comment| {
            let slide = if let Some(index) = course.slide_index(&comment.slide_id) {
                let title = course
                    .slides()
                    .nth(index)
                    .map_or("", |slide| slide.title.as_str());
                let name = if title.trim().is_empty() {
                    &comment.slide_id
                } else {
                    title.trim()
                };
                format!("Slide {}: {}", index.saturating_add(1), name)
            } else {
                course
                    .slide(&comment.slide_id)
                    .map_or_else(String::new, |slide| {
                        if slide.title.trim().is_empty() {
                            slide.id.clone()
                        } else {
                            slide.title.trim().to_owned()
                        }
                    })
            };
            serde_json::json!({
                "id": comment.id,
                "reply_to": comment.reply_to,
                "slide_id": comment.slide_id,
                "slide": slide,
                "slide_deleted": course.comment_slide_deleted(comment),
                "layer_id": comment.layer_id,
                "x": comment.x,
                "y": comment.y,
                "time_ms": comment.time_ms,
                "reviewer": comment.reviewer,
                "date": comment.date,
                "text": comment.text,
                "status": comment.status.as_str(),
                "round": comment.round,
                "course_id": comment.source_course_id,
                "course_version": comment.source_course_version,
            })
        })
        .collect();
    let count = comments.len();
    success(
        id,
        serde_json::json!({ "count": count, "comments": comments }),
    )
}

/// `comments.import {"csv": string|[string]}` or `{"csvs": [string]}`: merge
/// review CSV texts into the course comments as one undo step (the engine
/// command reports new, changed, unchanged, replies, slide-deleted,
/// other-course, older-version and rejected rows).
fn dispatch_comments_import(
    id: Json,
    host: &mut dyn ControlHost,
    p_map: &serde_json::Map<String, Json>,
) -> Json {
    let check_texts = |value: &Json, key: &str| -> Result<(), Json> {
        let bad = |message: String| error(id.clone(), CODE_INVALID_PARAMS, &message);
        match value {
            Json::String(text) => {
                if text.is_empty() {
                    Err(bad(format!("{key} must not be empty")))
                } else {
                    Ok(())
                }
            }
            Json::Array(items) => {
                if items.is_empty() {
                    return Err(bad(format!("{key} must not be empty")));
                }
                if items.iter().all(|item| item.is_string()) {
                    Ok(())
                } else {
                    Err(bad(format!("{key} entries must be strings")))
                }
            }
            _ => Err(bad(format!(
                "{key} must be a string or an array of strings"
            ))),
        }
    };
    let params = if let Some(csvs) = p_map.get("csvs") {
        if let Err(e) = check_texts(csvs, "csvs") {
            return e;
        }
        serde_json::json!({ "csvs": csvs })
    } else if let Some(csv) = p_map.get("csv") {
        if let Err(e) = check_texts(csv, "csv") {
            return e;
        }
        serde_json::json!({ "csv": csv })
    } else {
        return error(
            id.clone(),
            CODE_INVALID_PARAMS,
            "missing argument 'csv' (review CSV text, or an array of texts)",
        );
    };
    match host.run("comments.import_csv", &params) {
        Ok(res) => success(id, res),
        Err(e) => match e {
            HostError::Engine(msg) => error(id, CODE_ENGINE_ERROR, &msg),
            HostError::BadParams(msg) => error(id, CODE_INVALID_PARAMS, &msg),
            HostError::NotFound(msg) => error(id, CODE_NOT_FOUND, &msg),
            other => error(id, CODE_ENGINE_ERROR, &other.to_string()),
        },
    }
}

/// Course Autopilot options from `{"standard"?, "seeds"?}`; the standard
/// defaults to the course's last publish target, else SCORM 1.2.
fn prove_options(
    course: &Course,
    p_map: &serde_json::Map<String, Json>,
) -> Result<coursecraft_engine::autopilot::AutopilotOptions, String> {
    use coursecraft_engine::autopilot::{AutopilotOptions, DEFAULT_BANK_SEEDS};
    use coursecraft_engine::pretend_lms::LmsTestStandard;

    let standard = match p_map.get("standard") {
        None | Some(Json::Null) => course
            .editor
            .last_publish
            .as_ref()
            .map(|p| LmsTestStandard::from_publish_stem(&p.standard))
            .unwrap_or_default(),
        Some(v) => match v.as_str() {
            Some("scorm12" | "lti" | "web") => LmsTestStandard::Scorm12,
            Some("scorm2004") => LmsTestStandard::Scorm2004,
            Some("cmi5") => LmsTestStandard::Cmi5,
            Some("xapi") => LmsTestStandard::Xapi,
            Some(other) => {
                return Err(format!(
                    "unknown standard '{other}'; expected scorm12, scorm2004, cmi5, xapi, lti, or web"
                ));
            }
            None => {
                return Err(
                    "standard must be one of scorm12, scorm2004, cmi5, xapi, lti, or web"
                        .to_owned(),
                );
            }
        },
    };
    let seeds = match p_map.get("seeds") {
        None | Some(Json::Null) => DEFAULT_BANK_SEEDS,
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| "seeds must be a non-negative integer".to_owned())?,
    };
    Ok(AutopilotOptions {
        standard,
        seeds,
        ..AutopilotOptions::default()
    })
}
