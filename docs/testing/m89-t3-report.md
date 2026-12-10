# M89 T3 report: security and limits

Branch `m89-t3`. Every item was real; tests were written first where testable.

## Items

1. **Write roots: fixed (current folder dropped in the app).** The brief's wording ("drops the
   current folder") was read as "the sandbox should drop it": `default_write_roots` also allowed
   the process's current working folder, which for a launcher-started app is arbitrary (often the
   home folder or `/`). New `coursecraft_control::scoped_write_roots(project, data_dir)` gives the
   open project's folder (or the folder itself), the app's settings folder and the temp folder;
   `apps/coursecraft/src/control_adapter.rs` uses it. `default_write_roots` is unchanged for the
   headless `coursecraft-cli` / `coursecraft-mcp` processes, where the current folder is the user's
   chosen working folder. Choice: the temp folder stays (agents and scripts render there; dropping
   it would break untitled-course use). Media writes already refuse a symlinked `media/` folder
   (`write_sibling_media`, M55a tests `m55a_m02_write_sibling_media_refuses_symlink_before_writing_any_file`,
   folder.rs symlink checks): not changed.
   Test: `m89_t3_app_write_roots_leave_out_the_current_folder` (control, `m69_s2_tests.rs`).
2. **Agent MCP scoping: fixed.** `claude --help` (2.1.339) accepts `--strict-mcp-config` and
   `--mcp-config`; `codex exec --help` (0.174.0) has no strict MCP switch, and `-c mcp_servers={}`
   was checked with `codex -c 'mcp_servers={}' mcp list` (read-only): it merges, so the user's
   servers stay. Codex `exec` does accept `--ignore-user-config`, which is used instead. New
   `chat_argv_scoped` (Claude: `--strict-mcp-config --mcp-config '{"mcpServers":{}}'`; Codex:
   `--ignore-user-config` after `exec`). `run_chat` runs the scoped command first and, only when the
   output says it does not know one of those flags (`is_unknown_flag_error`), runs the plain
   `chat_argv` once. Choices: the generated config is **empty**, not "CourseCraft's server only":
   a chat request turns text into text and needs no editor tools, so the narrowest config names
   nothing. Trade-off for Codex: `config.toml` is skipped, so a custom model provider set only
   there is not used for these requests (sign-in still works); documented in `docs/automation.md`.
   No agent was run.
   Tests: `m89_t3_claude_chat_is_started_with_an_empty_strict_mcp_config`,
   `m89_t3_codex_chat_ignores_the_user_config_after_exec`, `m89_t3_unknown_flag_complaints_are_recognised`
   (ai); `m89_t3_an_agent_too_old_for_the_scoping_flags_gets_the_plain_command`,
   `m89_t3_the_first_chat_run_is_scoped_and_other_failures_do_not_retry` (app).
3. **Action cap: fixed (confirmed first).** Before the fix, 64 triggers on one `variable_changes`
   event ran 65,473 actions for one input (the 1024-event cap does not bound actions). New
   `MAX_ACTIONS_PER_INPUT = 4096` in `coursecraft-logic`, counted in `fire` across every event of an
   input (refilled when an input starts, also in `advance_next_unrestricted`); the 4097th action
   does not run, the queue is cleared and one warning is emitted. Logic Guard
   (`crates/course/src/logic_guard.rs`, `check_variable_cycles`) warns, per slide (base and layer
   triggers), about unconditional `variable_changes` triggers whose `set_variable` keeps changing
   (add/subtract/multiply/divide/toggle/random assign) and leads back to the watched variable.
   A condition counts as a guard; `assign` of a constant or a variable settles, so no warning.
   Master triggers are not followed (slide-level only). Spec: `docs/spec/triggers.md`, rule 7.
   Tests: `a_wide_trigger_loop_is_stopped_by_the_action_cap` (logic),
   `m89_t3_a_variable_cycle_without_a_guard_is_warned`,
   `m89_t3_guarded_or_converging_variable_chains_are_not_warned` (course).
4. **Preview `Host` check: fixed.** `host_header_allowed` accepts only `127.0.0.1:<port>` and
   `localhost:<port>` (any letter case); anything else, including a missing Host, gets
   `403 Forbidden`. Test: `m89_t3_the_preview_server_refuses_a_foreign_host_header`.
5. **Windows `control.json` ACL: left, documented.** The std library has no ACL API; a real owner-only
   ACL needs `unsafe` Win32 calls (forbidden) or an `icacls` subprocess with the user name (fragile:
   domain accounts, locales; a wrong grant could lock the user out). `docs/automation.md` now says the
   file inherits `%APPDATA%\CourseCraft`'s access list (user, SYSTEM, administrators on a default
   install), the token is new on every start, and portable copies inherit their folder's list.
6. **LRS key warning: fixed.** The Publish dialog warning now asks for a scoped, write-only key
   that can only send statements for this course, never an account or admin key. Test:
   `m89_t3_the_lrs_warning_recommends_a_scoped_write_only_key` (ui-egui). No ribbon/panel status
   change, so `docs/ui/` tables are unchanged.

## Files changed

`crates/control/src/{host.rs,lib.rs,m69_s2_tests.rs}`, `apps/coursecraft/src/{control_adapter.rs,agents.rs,preview_server.rs,bughunt_m24_preview.rs}`,
`crates/ai/src/agent_chat.rs`, `crates/logic/src/{lib.rs,run/mod.rs,m89_t3_tests.rs}`,
`crates/course/src/{logic_guard.rs,m51_logic_guard_tests.rs}`, `crates/ui-egui/src/{publish.rs,publish_tests.rs}`,
`docs/spec/triggers.md`, `docs/automation.md`, `CHANGELOG.md`, this report. No engine command was
added, so the golden lock is unchanged.

## Gate

`cargo xtask ci` passed (exit 0: fmt, clippy -D warnings, tests, layers). The first run found six existing preview-server tests (`bughunt_m24_preview.rs`) that sent no or a foreign `Host`; their `get_raw` helper now sends the right one.
