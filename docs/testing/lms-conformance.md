# LMS conformance runs

`cargo xtask lms-conformance` publishes the examples and plays them through the real web player in a browser, against independent SCORM and xAPI runtimes and real LMSs that run in Docker. It then checks what each one accepted and stored against the same inputs played in process. It complements the strict engines in `crates/strict-lms`, which hold our reading of the specifications: these runs show how other implementations read them.

The idea of checking a published package against scorm-again, a real LMS and a real LRS comes from the public notes of the Midline project (MPL-2.0). The notes were read for facts only, and no code was copied.

## Stages

| Stage | What it is | Standards | Starts in | Runs |
|---|---|---|---|---|
| `scorm-again` | [scorm-again](https://github.com/jcputney/scorm-again) 3.6.0 (MIT), an independent SCORM runtime, hosted by `xtask/lms-conformance/harness/` | SCORM 1.2, SCORM 2004 | seconds | by default, and in GitHub Actions (`lms-conformance.yml`) |
| `lrsql` | [lrsql](https://github.com/yetanalytics/lrsql) v0.9.14 (Apache-2.0), an xAPI LRS | xAPI | seconds | `--stage lrsql`, `--all` |
| `moodle` | Moodle 4.5.4 (Bitnami image) with MariaDB 11.4 | SCORM 1.2, SCORM 2004 | about 3 minutes the first time | `--stage moodle`, `--all` |
| `ilias` | ILIAS 10 (`srsolutions/ilias`) with MySQL 8.0 | SCORM 1.2, SCORM 2004 | about 5 minutes the first time | `--stage ilias`, `--all` |

The Chromium that drives the player is `selenium/standalone-chromium`, controlled over WebDriver by `xtask/src/lms_conformance/webdriver.rs`. Every image is pinned in `xtask/lms-conformance/compose.yaml`, and every port binds to `127.0.0.1`.

## Run it

Docker and `trunk` must be installed.

```sh
cargo xtask lms-conformance                         # fast stage only, as CI runs it
scripts/lms-conformance-all.sh                      # every stage
cargo xtask lms-conformance --stage moodle,ilias    # chosen stages
cargo xtask lms-conformance --scenario hello-pass   # chosen scenarios
cargo xtask lms-conformance --keep --no-build       # keep the containers up, reuse the built player
```

The report is `target/lms-conformance/report.md` (and `report.json`). Next to it, each run leaves what the runtime or LMS stored (`*.stored.json`, `*.calls.json`, `*.statements.json`) and a screenshot when playing failed. The exit code is 1 when any run failed. `cargo xtask ci` does not run these: it needs Docker.

## How a run works

1. **Player.** The web player is built with the `conformance-hook` feature into `target/lms-conformance/player/`. The feature adds `window.__coursecraftDrive`, which replays an `inputs.json` through the same input path as a learner's clicks, and pins the question bank draw seed to `simulate`'s default. No shipped player turns it on.
2. **Packages.** Every scenario's course is published per standard into `target/lms-conformance/packages/`. The packages are both unpacked and zipped.
3. **Scenarios.** These are the example input files the player replays end to end:
   - `hello-pass`;
   - `showcase-pass` and `showcase-fail`;
   - `reference-pass` and `reference-fail`;
   - `reference-resume`, which is two launches, `partial-1` then `partial-2-resume`;
   - `reference-completion-only`.

   A `tick` becomes a real wait, and every other input goes through the hook.
4. **Expectation.** The same inputs are played in process through `coursecraft-logic`, the LMS bridge and the strict engines (`xtask/src/lms_conformance/oracle.rs`). The last value written to each data model element is what the other side must hold. For xAPI, the expectation is the statements and the progress State document.
5. **Comparison.** Each check is a list of findings, and an empty list passes:
   - **scorm-again:** every call was accepted, each launch initialized and finished once, and the values sent and the values stored match the expectation.
   - **lrsql:** the statements read back match the expectation, compared by verb, object, success, completion, scaled score and response. The progress State document holds the same `completed` and `passed` flags.
   - **Moodle and ILIAS:** the values read from the LMS's database match the expectation. Values that depend on time or on how long a run took (`session_time`, `total_time`, `latency`, `time`, `timestamp`, `suspend_data`) are only checked to be there. `session_time` is checked through `total_time`, which is where an LMS keeps it. A normal `exit` (empty) leaves no row. Moodle must show a single attempt after a resume.

## Known LMS differences

ILIAS 10 stores SCORM 2004 data in its own tables (`ilSCORM2004StoreData`). Three of its storage habits are reported as notes, not failures, because scorm-again and Moodle store the same calls as sent:

- An interaction's objective is kept as a node objective, without its interaction.
- Correct response patterns are filed under another interaction. The stage still checks that every pattern was stored somewhere.
- A true-false response is kept as `1`, or as an empty value for `false`.

## What the runs found

- **xAPI resume (fixed).** lrsql refuses to overwrite a State document without `If-Match` or `If-None-Match` (409), as xAPI 2.0 requires. So on a second launch the player could no longer save its progress. The bridge now sends those headers, and the strict LRS enforces them (see `docs/spec/triggers.md`, xAPI progress).
- **Moodle SCORM 2004 responses (fixed).** Moodle accepts only `[A-Za-z0-9_.]` in a `short_identifier`. It silently dropped hotspot and drag-drop responses whose ids had `-`. Response tokens are now `[A-Za-z0-9_]`.
- **Harness: resume order (scorm-again).** scorm-again checks a stored `learner_response` against the interaction's `type`, so restoring a data model with keys in alphabetical order lost responses. The harness keeps the original order.
