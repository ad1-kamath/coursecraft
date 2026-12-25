//! MCP tool definitions, JSON schemas, and execution handlers.

use serde_json::Value as Json;

use crate::backend::McpBackend;

/// Tool metadata exposed in `tools/list`.
pub struct ToolDef {
    pub name: &'static str,
    pub description: &'static str,
    pub input_schema: Json,
}

/// All available MCP tools.
#[must_use]
pub fn all_tools() -> Vec<ToolDef> {
    vec![
        ToolDef {
            name: "command_list",
            description: "List available engine editing commands.",
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolDef {
            name: "command_run",
            description: "Execute a single engine command by id with parameters. Media cuts work here as in the editor: media.cut and media.restore take file-time start_ms/end_ms (media.set_trim trims the ends), so cutting ten seconds and putting two back is media.cut 10000..20000 then media.restore 14000..16000. After replacing a media file's bytes, media.fit_to_file {src, file_duration_ms} fits every clip using it to the new length. Slide designs: design.list, slide.design_fit, slide.set_design. Theme packs: theme.pack_list, theme.pack_preview, theme.apply_pack {pack: \"builtin:<key>\" or a .cctheme path, variant?, colors_only?, templates?}. Change designs or themes only when the author asks; do not rate or suggest them.",
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Command id, e.g. slide.add" },
                    "params": { "type": "object", "description": "Command parameters" }
                },
                "required": ["id"]
            }),
        },
        ToolDef {
            name: "command_batch",
            description: "Execute a batch of engine commands atomically with one undo step.",
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "steps": {
                        "type": "array",
                        "description": "List of command steps to execute",
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": { "type": "string" },
                                "params": { "type": "object" }
                            },
                            "required": ["id"]
                        }
                    }
                },
                "required": ["steps"]
            }),
        },
        ToolDef {
            name: "course_inspect",
            description: "Inspect the course document model or a value at a JSON pointer.",
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "pointer": {
                        "type": "string",
                        "description": "Optional RFC 6901 JSON pointer (e.g. /title or /scenes/0)"
                    }
                }
            }),
        },
        ToolDef {
            name: "validate",
            description: "Validate the course for structure and trigger errors. On a clip with removed parts, a cue point inside a removed part is warned about by name.",
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolDef {
            name: "prove",
            description: "Run Course Autopilot to verify pass, fail, resume, and LMS reporting.",
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "standard": {
                        "type": "string",
                        "enum": ["scorm12", "scorm2004", "cmi5", "xapi", "lti", "web"],
                        "description": "LMS/LRS standard to test against (defaults to last publish standard or scorm12)"
                    },
                    "seeds": {
                        "type": "integer",
                        "description": "Number of question-bank draw seeds to test (1..=20, default 10)"
                    }
                }
            }),
        },
        ToolDef {
            name: "course_report",
            description: "Course report: every publish check (validation, Logic Guard, accessibility) and the Test course (Course Autopilot) results, sorted into Fix before publishing, Check in Preview and Nothing to do. Returns JSON with a `markdown` copy to hand to a reviewer.",
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "standard": {
                        "type": "string",
                        "enum": ["scorm12", "scorm2004", "cmi5", "xapi", "lti", "web"],
                        "description": "Target to check for (defaults to last publish standard or scorm12)"
                    },
                    "seeds": {
                        "type": "integer",
                        "description": "Question-bank draw seeds for Test course (1..=20, default 10)"
                    },
                    "test": {
                        "type": "boolean",
                        "description": "Run Test course (default true); false reports the static checks only"
                    },
                    "view": {
                        "type": "string",
                        "enum": ["issue", "slide"],
                        "description": "Order of the Markdown copy: by issue (default) or by slide"
                    }
                }
            }),
        },
        ToolDef {
            name: "simulate",
            description: "Simulate player inputs on the course and return emitted effects. media_time inputs are in file time: a report inside a removed part seeks to that part's end and cues inside it do not fire.",
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "inputs": {
                        "type": "array",
                        "description": "Player inputs to feed sequentially",
                        "items": { "type": "object" }
                    },
                    "start_slide": {
                        "type": "string",
                        "description": "Optional start slide ID override"
                    },
                    "seed": {
                        "type": "integer",
                        "description": "Optional question-bank draw seed"
                    }
                },
                "required": ["inputs"]
            }),
        },
        ToolDef {
            name: "theme_pack_save",
            description: "Save the course's look (colours, fonts, slide designs, templates) as a .cctheme theme pack file.",
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Where to write, ending in .cctheme" },
                    "name": { "type": "string", "description": "Pack name (default: the course title)" },
                    "author": { "type": "string" },
                    "licence": { "type": "string" },
                    "description": { "type": "string" }
                },
                "required": ["path"]
            }),
        },
        ToolDef {
            name: "selection_get",
            description: "Get the current slide, layer, and object selection.",
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolDef {
            name: "selection_set",
            description: "Set the current slide, layer, and object selection.",
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "slide": { "type": "string", "description": "Slide ID to select" },
                    "layer": {
                        "type": ["string", "null"],
                        "description": "Layer ID to select, or null to clear"
                    },
                    "object": {
                        "type": ["string", "null"],
                        "description": "Object ID to select, or null to clear"
                    }
                }
            }),
        },
        ToolDef {
            name: "undo",
            description: "Undo the last mutating command.",
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolDef {
            name: "redo",
            description: "Redo the last undone command.",
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolDef {
            name: "session_info",
            description: "Get session metadata, dirty state, revision, and undo availability.",
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolDef {
            name: "file_save",
            description: "Save the course to a .ccraft package or course.json folder.",
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Filesystem path to save to" }
                }
            }),
        },
        ToolDef {
            name: "file_open",
            description: "Open a course from a .ccraft file or course.json folder.",
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Filesystem path to load" },
                    "force": { "type": "boolean", "description": "Discard unsaved changes if dirty" }
                },
                "required": ["path"]
            }),
        },
        ToolDef {
            name: "comments_list",
            description: "List the course's review comments, optionally only those with one status. Each comment carries its slide label and whether its slide was deleted.",
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "status": {
                        "type": "string",
                        "enum": ["open", "fixed", "won't fix"],
                        "description": "Only list comments with this status"
                    }
                }
            }),
        },
        ToolDef {
            name: "comments_export",
            description: "Export every review comment as a review CSV text (UTF-8 with BOM, comma-delimited), with its row count.",
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolDef {
            name: "import_feedback",
            description: "Merge reviewers' feedback CSV text(s) into the course comments as one undo step and return the merge summary (new, changed, unchanged, replies, slide-deleted, other-course, older-version, rejected rows).",
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "csv": {
                        "description": "One review CSV text, or an array of review CSV texts",
                        "anyOf": [
                            { "type": "string" },
                            { "type": "array", "items": { "type": "string" } }
                        ]
                    },
                    "csvs": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Review CSV texts to merge (instead of csv)"
                    }
                }
            }),
        },
        ToolDef {
            name: "render_preview",
            description: "Render a slide to PNG without a window and return an image preview and slide metadata.",
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "slide": {
                        "type": "string",
                        "description": "Optional slide ID to render (defaults to current selection)"
                    },
                    "width": {
                        "type": "integer",
                        "description": "Width in pixels (default 960, clamp 16..=4096)"
                    },
                    "mode": {
                        "type": "string",
                        "enum": ["authoring", "player"],
                        "description": "Rendering mode: authoring (static/edit preview) or player (interactive simulation state)"
                    },
                    "layers": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Specific layer IDs to compose on top"
                    },
                    "at_ms": {
                        "type": "integer",
                        "description": "Timestamp in milliseconds to tick to in player mode (default: slide duration)"
                    }
                }
            }),
        },
    ]
}

fn as_text_content(val: Json) -> Vec<Json> {
    let pretty_text = serde_json::to_string_pretty(&val).unwrap_or_default();
    vec![serde_json::json!({
        "type": "text",
        "text": pretty_text,
    })]
}

/// Execute a tool call against the backend.
pub fn call_tool(
    name: &str,
    arguments: &Json,
    backend: &mut dyn McpBackend,
) -> Result<Vec<Json>, String> {
    let empty_map = serde_json::Map::new();
    let args = arguments.as_object().unwrap_or(&empty_map);

    match name {
        "command_list" => backend
            .call("commands.list", serde_json::json!({}))
            .map(as_text_content),

        "command_run" => {
            let id = args
                .get("id")
                .and_then(Json::as_str)
                .ok_or_else(|| "missing argument 'id'".to_string())?;
            let params = args
                .get("params")
                .cloned()
                .unwrap_or_else(|| serde_json::json!({}));
            backend
                .call(
                    "command.run",
                    serde_json::json!({ "id": id, "params": params }),
                )
                .map(as_text_content)
        }

        "command_batch" => {
            let steps = args
                .get("steps")
                .ok_or_else(|| "missing argument 'steps'".to_string())?;
            backend
                .call("command.batch", serde_json::json!({ "steps": steps }))
                .map(as_text_content)
        }

        "course_inspect" => {
            let mut params = serde_json::Map::new();
            if let Some(pointer) = args.get("pointer")
                && !pointer.is_null()
            {
                params.insert("pointer".to_string(), pointer.clone());
            }
            backend
                .call("course.get", Json::Object(params))
                .map(as_text_content)
        }

        "validate" => backend
            .call("course.validate", serde_json::json!({}))
            .map(as_text_content),

        "prove" => {
            let mut params = serde_json::Map::new();
            if let Some(std_val) = args.get("standard")
                && !std_val.is_null()
            {
                params.insert("standard".to_string(), std_val.clone());
            }
            if let Some(seeds) = args.get("seeds")
                && !seeds.is_null()
            {
                params.insert("seeds".to_string(), seeds.clone());
            }
            backend
                .call("course.prove", Json::Object(params))
                .map(as_text_content)
        }

        "course_report" => {
            let mut params = serde_json::Map::new();
            for key in ["standard", "seeds", "test", "view"] {
                if let Some(value) = args.get(key)
                    && !value.is_null()
                {
                    params.insert(key.to_string(), value.clone());
                }
            }
            backend
                .call("course.report", Json::Object(params))
                .map(as_text_content)
        }

        "simulate" => {
            let inputs = args
                .get("inputs")
                .ok_or_else(|| "missing argument 'inputs'".to_string())?;
            let mut params = serde_json::Map::new();
            params.insert("inputs".to_string(), inputs.clone());
            if let Some(ss) = args.get("start_slide")
                && !ss.is_null()
            {
                params.insert("start_slide".to_string(), ss.clone());
            }
            if let Some(seed) = args.get("seed")
                && !seed.is_null()
            {
                params.insert("seed".to_string(), seed.clone());
            }
            backend
                .call("preview.run_inputs", Json::Object(params))
                .map(as_text_content)
        }

        "selection_get" => backend
            .call("selection.get", serde_json::json!({}))
            .map(as_text_content),

        "selection_set" => {
            let mut params = serde_json::Map::new();
            if let Some(slide) = args.get("slide")
                && !slide.is_null()
            {
                params.insert("slide".to_string(), slide.clone());
            }
            if let Some(layer) = args.get("layer") {
                params.insert("layer".to_string(), layer.clone());
            }
            if let Some(object) = args.get("object") {
                params.insert("object".to_string(), object.clone());
            }
            backend
                .call("selection.set", Json::Object(params))
                .map(as_text_content)
        }

        "undo" => backend
            .call("edit.undo", serde_json::json!({}))
            .map(as_text_content),

        "redo" => backend
            .call("edit.redo", serde_json::json!({}))
            .map(as_text_content),

        "session_info" => backend
            .call("session.info", serde_json::json!({}))
            .map(as_text_content),

        "file_save" => {
            let mut params = serde_json::Map::new();
            if let Some(path) = args.get("path")
                && !path.is_null()
            {
                params.insert("path".to_string(), path.clone());
            }
            backend
                .call("file.save", Json::Object(params))
                .map(as_text_content)
        }

        "file_open" => {
            let path = args
                .get("path")
                .and_then(Json::as_str)
                .ok_or_else(|| "missing argument 'path'".to_string())?;
            let mut params = serde_json::Map::new();
            params.insert("path".to_string(), Json::String(path.to_string()));
            if let Some(force) = args.get("force")
                && !force.is_null()
            {
                params.insert("force".to_string(), force.clone());
            }
            backend
                .call("file.open", Json::Object(params))
                .map(as_text_content)
        }

        "theme_pack_save" => {
            let mut params = serde_json::Map::new();
            for key in ["path", "name", "author", "licence", "description"] {
                if let Some(value) = args.get(key)
                    && !value.is_null()
                {
                    params.insert(key.to_string(), value.clone());
                }
            }
            backend
                .call("pack.save", Json::Object(params))
                .map(as_text_content)
        }

        "comments_list" => {
            let mut params = serde_json::Map::new();
            if let Some(status) = args.get("status")
                && !status.is_null()
            {
                params.insert("status".to_string(), status.clone());
            }
            backend
                .call("comments.list", Json::Object(params))
                .map(as_text_content)
        }

        "comments_export" => backend
            .call("comments.export", serde_json::json!({}))
            .map(as_text_content),

        "import_feedback" => {
            let params = if let Some(csvs) = args.get("csvs")
                && !csvs.is_null()
            {
                serde_json::json!({ "csvs": csvs })
            } else if let Some(csv) = args.get("csv")
                && !csv.is_null()
            {
                serde_json::json!({ "csv": csv })
            } else {
                return Err(
                    "missing argument 'csv' (review CSV text, or an array of texts)".to_string(),
                );
            };
            backend.call("comments.import", params).map(as_text_content)
        }

        "render_preview" => {
            let mut params = serde_json::Map::new();
            if let Some(slide) = args.get("slide")
                && !slide.is_null()
            {
                params.insert("slide".to_string(), slide.clone());
            }
            let width = if let Some(w) = args.get("width")
                && !w.is_null()
            {
                params.insert("width".to_string(), w.clone());
                w.as_u64().unwrap_or(960)
            } else {
                params.insert("width".to_string(), Json::Number(960.into()));
                960
            };

            let mode_str = if let Some(m) = args.get("mode")
                && !m.is_null()
            {
                params.insert("mode".to_string(), m.clone());
                m.as_str().unwrap_or("authoring")
            } else {
                params.insert("mode".to_string(), Json::String("authoring".to_string()));
                "authoring"
            };

            if let Some(layers) = args.get("layers") {
                params.insert("layers".to_string(), layers.clone());
            }
            if let Some(at_ms) = args.get("at_ms")
                && !at_ms.is_null()
            {
                params.insert("at_ms".to_string(), at_ms.clone());
            }

            let res = backend.call("render.slide", Json::Object(params))?;
            let data = res["png_base64"]
                .as_str()
                .ok_or_else(|| "missing png_base64 in render response".to_string())?;
            let w = res["width"].as_u64().unwrap_or(width);
            let h = res["height"].as_u64().unwrap_or(0);
            let title = res.get("title").and_then(Json::as_str).unwrap_or("Slide");

            Ok(vec![
                serde_json::json!({
                    "type": "image",
                    "data": data,
                    "mimeType": "image/png",
                }),
                serde_json::json!({
                    "type": "text",
                    "text": format!("{title} — {w}×{h}, {mode_str}"),
                }),
            ])
        }

        unknown => Err(format!("unknown tool: {unknown}")),
    }
}
