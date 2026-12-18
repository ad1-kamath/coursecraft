//! Sandboxed native desktop `RunJavaScript` runner using `boa_engine` in an
//! isolated child process.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant};

use boa_engine::module::{ModuleLoader, ModuleRequest, Referrer};
use boa_engine::object::ObjectInitializer;
use boa_engine::vm::RuntimeLimits;
use boa_engine::{
    Context, JsArgs as _, JsError, JsNativeError, JsResult, JsValue, NativeFunction, js_string,
};
use coursecraft_course::{Value, ValueKind};
use coursecraft_logic::{Input, Player};

use crate::js_bridge::JsHostState;

/// Hidden CLI flag used to run one script in an isolated child process.
pub const RUN_SCRIPT_FLAG: &str = "--run-script";

/// Maximum wall-clock time a single script child process may run.
pub const MAX_SCRIPT_WALL_TIME: Duration = Duration::from_secs(1);

/// Maximum total wall-clock time all scripts in a single player turn may take.
pub const MAX_TURN_JS_TIME: Duration = Duration::from_secs(2);

/// Maximum JSON reply size accepted from the child process (1 MiB).
pub const MAX_CHILD_REPLY_BYTES: usize = 1024 * 1024;

/// Maximum JSON request size accepted by the child process on stdin (8 MiB).
const MAX_CHILD_REQUEST_BYTES: u64 = 8 * 1024 * 1024;

/// Default `boa_engine` loop iteration limit inside the child process.
const DEFAULT_LOOP_LIMIT: u64 = 500_000;

/// Default `boa_engine` call recursion limit inside the child process.
const DEFAULT_RECURSION_LIMIT: usize = 128;

/// Default `boa_engine` VM value stack limit inside the child process.
const DEFAULT_STACK_SIZE_LIMIT: usize = 1024;

/// Output of a native `RunJavaScript` execution: follow-up runtime inputs and
/// any host/script warnings.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct JsRunResult {
    pub inputs: Vec<Input>,
    pub warnings: Vec<String>,
}

impl JsRunResult {
    fn to_json_bytes(&self) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(&serde_json::json!({
            "inputs": self.inputs,
            "warnings": self.warnings,
        }))
    }

    pub(crate) fn from_json_slice(bytes: &[u8]) -> Result<Self, serde_json::Error> {
        let mut obj: serde_json::Map<String, serde_json::Value> = serde_json::from_slice(bytes)?;
        let inputs = obj
            .remove("inputs")
            .map(serde_json::from_value)
            .transpose()?
            .unwrap_or_default();
        let warnings = obj
            .remove("warnings")
            .map(serde_json::from_value)
            .transpose()?
            .unwrap_or_default();
        Ok(Self { inputs, warnings })
    }
}

pub(crate) fn encode_child_request(
    code: &str,
    kinds: &HashMap<String, ValueKind>,
    values: &HashMap<String, Value>,
) -> Result<Vec<u8>, serde_json::Error> {
    let finite_values: HashMap<&str, &Value> = values
        .iter()
        .filter(|(_, value)| !matches!(value, Value::Number(n) if !n.is_finite()))
        .map(|(name, value)| (name.as_str(), value))
        .collect();
    serde_json::to_vec(&serde_json::json!({
        "code": code,
        "kinds": kinds,
        "values": finite_values,
    }))
}

pub(crate) struct ChildRequest {
    pub(crate) code: String,
    pub(crate) kinds: HashMap<String, ValueKind>,
    pub(crate) values: HashMap<String, Value>,
}

pub(crate) fn decode_child_request(bytes: &[u8]) -> Result<ChildRequest, serde_json::Error> {
    let mut obj: serde_json::Map<String, serde_json::Value> = serde_json::from_slice(bytes)?;
    let code = obj
        .remove("code")
        .map(serde_json::from_value)
        .transpose()?
        .unwrap_or_default();
    let kinds = obj
        .remove("kinds")
        .map(serde_json::from_value)
        .transpose()?
        .unwrap_or_default();
    let values = obj
        .remove("values")
        .map(serde_json::from_value)
        .transpose()?
        .unwrap_or_default();
    Ok(ChildRequest {
        code,
        kinds,
        values,
    })
}

/// Run `code` for `player` in an isolated child process, bounded by
/// [`MAX_SCRIPT_WALL_TIME`] and `turn_deadline`.
#[must_use]
pub fn run_javascript(
    player: &Player<'_>,
    code: &str,
    turn_deadline: Option<Instant>,
) -> JsRunResult {
    if code.len() > coursecraft_course::MAX_JAVASCRIPT_BYTES {
        return JsRunResult {
            inputs: Vec::new(),
            warnings: vec![format!(
                "JavaScript code exceeds {} bytes; skipped",
                coursecraft_course::MAX_JAVASCRIPT_BYTES
            )],
        };
    }

    let host = JsHostState::from_player(player);
    let (kinds, values) = host.snapshot();
    #[cfg(test)]
    {
        let _ = turn_deadline;
        run_javascript_in_process(code, kinds.clone(), values.clone())
    }
    #[cfg(not(test))]
    {
        let Ok(exe) = std::env::current_exe() else {
            return JsRunResult {
                inputs: Vec::new(),
                warnings: vec!["JavaScript failed: could not locate player executable".to_owned()],
            };
        };
        run_javascript_in_child(
            &exe,
            code,
            kinds,
            values,
            MAX_SCRIPT_WALL_TIME,
            turn_deadline,
        )
    }
}

/// Spawn `exe --run-script` to execute `code` against the snapshotted variables.
pub(crate) fn run_javascript_in_child(
    exe: &Path,
    code: &str,
    kinds: &HashMap<String, ValueKind>,
    values: &HashMap<String, Value>,
    per_script_timeout: Duration,
    turn_deadline: Option<Instant>,
) -> JsRunResult {
    if code.len() > coursecraft_course::MAX_JAVASCRIPT_BYTES {
        return JsRunResult {
            inputs: Vec::new(),
            warnings: vec![format!(
                "JavaScript code exceeds {} bytes; skipped",
                coursecraft_course::MAX_JAVASCRIPT_BYTES
            )],
        };
    }

    let timeout = match turn_deadline {
        Some(deadline) => {
            let Some(remaining) = deadline
                .checked_duration_since(Instant::now())
                .filter(|d| !d.is_zero())
            else {
                return JsRunResult {
                    inputs: Vec::new(),
                    warnings: vec!["The script took too long".to_owned()],
                };
            };
            per_script_timeout.min(remaining)
        }
        None => per_script_timeout,
    };
    if timeout.is_zero() {
        return JsRunResult {
            inputs: Vec::new(),
            warnings: vec!["The script took too long".to_owned()],
        };
    }

    let Ok(payload) = encode_child_request(code, kinds, values) else {
        return JsRunResult {
            inputs: Vec::new(),
            warnings: vec!["JavaScript failed: could not encode script state".to_owned()],
        };
    };

    let mut cmd = Command::new(exe);
    cmd.arg(RUN_SCRIPT_FLAG)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(err) => {
            return JsRunResult {
                inputs: Vec::new(),
                warnings: vec![format!(
                    "JavaScript failed: could not start script process ({err})"
                )],
            };
        }
    };

    let Some(mut stdin) = child.stdin.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return JsRunResult {
            inputs: Vec::new(),
            warnings: vec!["JavaScript failed: missing script stdin pipe".to_owned()],
        };
    };
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return JsRunResult {
            inputs: Vec::new(),
            warnings: vec!["JavaScript failed: missing script stdout pipe".to_owned()],
        };
    };

    // Drain stdout on a background thread so a full pipe cannot deadlock.
    let reader = std::thread::spawn(move || -> std::io::Result<Vec<u8>> {
        let mut buf = Vec::new();
        stdout
            .take((MAX_CHILD_REPLY_BYTES + 1) as u64)
            .read_to_end(&mut buf)?;
        Ok(buf)
    });

    // Write the request and close stdin so the child sees EOF.
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&payload);
        let _ = stdin.flush();
    });

    let deadline = Instant::now() + timeout;
    let exit_status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {
                let now = Instant::now();
                if now >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Err("The script took too long".to_owned());
                }
                std::thread::sleep(
                    Duration::from_millis(5).min(deadline.saturating_duration_since(now)),
                );
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(format!("JavaScript failed: {err}"));
            }
        }
    };

    let _ = writer.join();
    let stdout_bytes = reader.join().ok().and_then(Result::ok);

    match exit_status {
        Err(message) => JsRunResult {
            inputs: Vec::new(),
            warnings: vec![message],
        },
        Ok(status) => {
            let Some(bytes) = stdout_bytes else {
                return JsRunResult {
                    inputs: Vec::new(),
                    warnings: vec![format!(
                        "JavaScript failed: script process exited ({status})"
                    )],
                };
            };
            if bytes.len() > MAX_CHILD_REPLY_BYTES {
                return JsRunResult {
                    inputs: Vec::new(),
                    warnings: vec!["JavaScript output exceeded 1 MiB limit; ignored".to_owned()],
                };
            }
            if !status.success() {
                return JsRunResult {
                    inputs: Vec::new(),
                    warnings: vec![format!(
                        "JavaScript failed: script process exited unexpectedly ({status})"
                    )],
                };
            }
            match JsRunResult::from_json_slice(&bytes) {
                Ok(result) => result,
                Err(_) => JsRunResult {
                    inputs: Vec::new(),
                    warnings: vec![format!(
                        "JavaScript failed: script process exited unexpectedly ({status})"
                    )],
                },
            }
        }
    }
}

/// Entry point for the `--run-script` child process. Reads [`ChildRequest`]
/// from stdin, executes it in a sandboxed `boa_engine::Context`, and writes
/// [`JsRunResult`] to stdout.
#[must_use]
pub fn run_child_cli() -> i32 {
    let mut input_bytes = Vec::new();
    if std::io::stdin()
        .take(MAX_CHILD_REQUEST_BYTES)
        .read_to_end(&mut input_bytes)
        .is_err()
    {
        return 1;
    }
    let Ok(request) = decode_child_request(&input_bytes) else {
        return 1;
    };
    let result = run_javascript_in_process(&request.code, request.kinds, request.values);
    let Ok(encoded) = result.to_json_bytes() else {
        return 1;
    };
    let mut stdout = std::io::stdout().lock();
    if stdout.write_all(&encoded).is_err() || stdout.flush().is_err() {
        return 1;
    }
    0
}

struct RejectingModuleLoader;

impl ModuleLoader for RejectingModuleLoader {
    async fn load_imported_module(
        self: Rc<Self>,
        _referrer: Referrer,
        _request: ModuleRequest,
        _context: &RefCell<&mut Context>,
    ) -> JsResult<boa_engine::Module> {
        Err(JsNativeError::error()
            .with_message("Module imports are disabled")
            .into())
    }
}

/// Execute `code` in-process inside a fresh, sandboxed `boa_engine::Context`.
///
/// Used both by [`run_child_cli`] and directly by contract tests.
#[must_use]
pub fn run_javascript_in_process(
    code: &str,
    kinds: HashMap<String, ValueKind>,
    values: HashMap<String, Value>,
) -> JsRunResult {
    if code.len() > coursecraft_course::MAX_JAVASCRIPT_BYTES {
        return JsRunResult {
            inputs: Vec::new(),
            warnings: vec![format!(
                "JavaScript code exceeds {} bytes; skipped",
                coursecraft_course::MAX_JAVASCRIPT_BYTES
            )],
        };
    }

    let state: Rc<RefCell<Option<JsHostState>>> = Rc::new(RefCell::new(Some(
        JsHostState::from_snapshot(kinds, values),
    )));

    let Ok(mut context) = Context::builder()
        .module_loader(Rc::new(RejectingModuleLoader))
        .build()
    else {
        return JsRunResult {
            inputs: Vec::new(),
            warnings: vec!["JavaScript failed: could not initialize engine".to_owned()],
        };
    };

    let mut limits = RuntimeLimits::default();
    limits.set_loop_iteration_limit(DEFAULT_LOOP_LIMIT);
    limits.set_recursion_limit(DEFAULT_RECURSION_LIMIT);
    limits.set_stack_size_limit(DEFAULT_STACK_SIZE_LIMIT);
    context.set_runtime_limits(limits);
    context.insert_data(Rc::clone(&state));

    let get_var = NativeFunction::from_copy_closure(|_this, args, ctx| {
        let Some(name) = args.get_or_undefined(0).as_string() else {
            return Ok(JsValue::undefined());
        };
        let name_str = name.to_std_string_escaped();
        let Some(state_rc) = ctx.get_data::<Rc<RefCell<Option<JsHostState>>>>() else {
            return Ok(JsValue::undefined());
        };
        let borrow = state_rc.borrow();
        let Some(host) = borrow.as_ref() else {
            return Ok(JsValue::undefined());
        };
        Ok(host
            .get_var(&name_str)
            .map_or_else(JsValue::undefined, to_boa_value))
    });

    let set_var = NativeFunction::from_copy_closure(|_this, args, ctx| {
        let Some(state_rc) = ctx.get_data::<Rc<RefCell<Option<JsHostState>>>>() else {
            return Ok(JsValue::undefined());
        };
        let Ok(mut borrow) = state_rc.try_borrow_mut() else {
            return Ok(JsValue::undefined());
        };
        let Some(host) = borrow.as_mut() else {
            return Ok(JsValue::undefined());
        };
        let Some(name) = args.get_or_undefined(0).as_string() else {
            host.set_var_invalid_name();
            return Ok(JsValue::undefined());
        };
        let name_str = name.to_std_string_escaped();
        let Some(kind) = host.var_kind(&name_str) else {
            host.set_var_unknown(&name_str);
            return Ok(JsValue::undefined());
        };
        let val_arg = args.get_or_undefined(1);
        let converted = match kind {
            ValueKind::Bool => val_arg.as_boolean().map(Value::Bool),
            ValueKind::Number => val_arg
                .as_number()
                .filter(|number| number.is_finite())
                .map(Value::Number),
            ValueKind::Text => val_arg
                .as_string()
                .map(|s| Value::Text(s.to_std_string_escaped())),
        };
        if let Some(converted) = converted {
            host.set_var(&name_str, converted);
        } else {
            host.set_var_invalid_value(&name_str);
        }
        Ok(JsValue::undefined())
    });

    let jump = NativeFunction::from_copy_closure(|_this, args, ctx| {
        if let Some(state_rc) = ctx.get_data::<Rc<RefCell<Option<JsHostState>>>>()
            && let Ok(mut borrow) = state_rc.try_borrow_mut()
            && let Some(host) = borrow.as_mut()
        {
            if let Some(slide) = args.get_or_undefined(0).as_string() {
                host.jump(slide.to_std_string_escaped());
            } else {
                host.jump_invalid_slide();
            }
        }
        Ok(JsValue::undefined())
    });

    let helper = ObjectInitializer::new(&mut context)
        .function(get_var, js_string!("getVar"), 1)
        .function(set_var, js_string!("setVar"), 2)
        .function(jump, js_string!("jump"), 1)
        .build();

    let exec_result = compile_and_call(&mut context, code, &helper.into());

    let mut host = state
        .borrow_mut()
        .take()
        .unwrap_or_else(|| JsHostState::from_snapshot(HashMap::new(), HashMap::new()));
    if let Err(err) = exec_result {
        host.push_warning(format!("JavaScript failed: {}", format_js_error(&err)));
    }
    let (inputs, warnings) = host.into_results();
    JsRunResult { inputs, warnings }
}

fn compile_and_call(context: &mut Context, code: &str, helper: &JsValue) -> JsResult<()> {
    let fn_ctor = context
        .global_object()
        .get(js_string!("Function"), context)?;
    let Some(ctor_obj) = fn_ctor.as_object() else {
        return Err(JsError::from_opaque(JsValue::from(js_string!(
            "Function constructor unavailable"
        ))));
    };
    let func_obj = ctor_obj.construct(
        &[
            JsValue::from(js_string!("CourseCraft")),
            JsValue::from(js_string!(code)),
        ],
        Some(&ctor_obj),
        context,
    )?;
    let _ = func_obj.call(&JsValue::undefined(), std::slice::from_ref(helper), context)?;
    Ok(())
}

fn format_js_error(err: &JsError) -> String {
    err.to_string()
}

fn to_boa_value(value: &Value) -> JsValue {
    match value {
        Value::Bool(b) => JsValue::from(*b),
        Value::Number(n) => JsValue::from(*n),
        Value::Text(s) => JsValue::from(js_string!(s.as_str())),
    }
}
