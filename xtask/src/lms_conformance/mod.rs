//! `cargo xtask lms-conformance`: publish the examples, play them through the
//! real web player against independent SCORM / xAPI runtimes and real LMSs
//! running in Docker, and check what they stored against an in-process run.
//!
//! Stages: `scorm-again` (fast, the default), `lrsql`, `moodle`, `ilias`.
//! `--all` runs every stage. See docs/testing/lms-conformance.md.

mod checks;
mod driver;
mod ilias;
mod lrsql;
mod moodle;
mod oracle;
mod scorm_again;
mod webdriver;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use coursecraft_course::Course;
use coursecraft_lms::Standard;
use coursecraft_logic::Input;
use serde_json::{Value, json};

const STAGES: [&str; 4] = ["scorm-again", "lrsql", "moodle", "ilias"];
const COMPOSE: &str = "xtask/lms-conformance/compose.yaml";
const WEBDRIVER_PORT: u16 = 4444;
const HARNESS_PORT: u16 = 8790;
const LRS_PORT: u16 = 8791;
const MOODLE_PORT: u16 = 8792;
const ILIAS_PORT: u16 = 8793;

/// One course played through one or more launches.
pub struct Scenario {
    pub name: String,
    /// Package folder stem, shared by scenarios that use the same course.
    pub course_key: String,
    pub course_path: PathBuf,
    pub course: Course,
    /// Raw inputs per launch, as sent to the player.
    pub launches: Vec<Vec<Value>>,
    /// The same inputs, parsed, for the in-process run.
    parsed: Vec<Vec<Input>>,
}

impl Scenario {
    /// The published package folder for a standard.
    pub fn package(&self, standard: &str) -> String {
        format!("{}-{standard}", self.course_key)
    }

    /// The in-process expectation for a SCORM standard.
    pub fn expected(&self, standard: &str) -> oracle::Expected {
        let standard = if standard == "scorm2004" {
            Standard::Scorm2004
        } else {
            Standard::Scorm12
        };
        oracle::scorm(&self.course, &self.parsed, standard)
    }
}

/// Settings shared by the stages.
pub struct Run {
    pub out: PathBuf,
    /// The harness as the browser container sees it.
    pub harness_in_net: String,
}

/// The result of one scenario on one stage and standard.
pub struct Outcome {
    pub stage: String,
    pub scenario: String,
    pub standard: String,
    pub checks: Vec<(String, checks::Findings)>,
    pub notes: Vec<String>,
    /// How many expected element values were compared.
    pub compared: usize,
}

impl Outcome {
    fn new(stage: &str, scenario: &Scenario, standard: &str) -> Self {
        Self {
            stage: stage.to_owned(),
            scenario: scenario.name.clone(),
            standard: standard.to_owned(),
            checks: Vec::new(),
            notes: Vec::new(),
            compared: 0,
        }
    }

    fn check(&mut self, name: &str, findings: checks::Findings) {
        self.checks.push((name.to_owned(), findings));
    }

    fn fail(&mut self, name: &str, error: String) {
        self.checks.push((name.to_owned(), vec![error]));
    }

    fn note(&mut self, note: String) {
        self.notes.push(note);
    }

    fn passed(&self) -> bool {
        self.checks.iter().all(|(_, findings)| findings.is_empty())
    }
}

/// The scenarios: every example input file the player can replay end to end.
const SCENARIOS: &[(&str, &str, &str, &[&str])] = &[
    (
        "hello-pass",
        "hello",
        "examples/hello-course/course.json",
        &["examples/hello-course/pass.inputs.json"],
    ),
    (
        "showcase-pass",
        "showcase",
        "examples/showcase/course.json",
        &["examples/showcase/pass.inputs.json"],
    ),
    (
        "showcase-fail",
        "showcase",
        "examples/showcase/course.json",
        &["examples/showcase/fail.inputs.json"],
    ),
    (
        "reference-pass",
        "reference",
        "examples/reference-course/course.json",
        &["examples/reference-course/pass.inputs.json"],
    ),
    (
        "reference-fail",
        "reference",
        "examples/reference-course/course.json",
        &["examples/reference-course/fail.inputs.json"],
    ),
    (
        "reference-resume",
        "reference",
        "examples/reference-course/course.json",
        &[
            "examples/reference-course/partial-1.inputs.json",
            "examples/reference-course/partial-2-resume.inputs.json",
        ],
    ),
    (
        "reference-completion-only",
        "completion-only",
        "examples/reference-course/completion-only.json",
        &["examples/reference-course/completion-only.inputs.json"],
    ),
];

struct Options {
    stages: Vec<String>,
    only: Vec<String>,
    keep: bool,
    no_build: bool,
}

fn parse(args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut options = Options {
        stages: vec!["scorm-again".to_owned()],
        only: Vec::new(),
        keep: false,
        no_build: false,
    };
    let mut args = args;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--all" => options.stages = STAGES.iter().map(|s| (*s).to_owned()).collect(),
            "--stage" => {
                let value = args.next().ok_or("--stage needs a value")?;
                options.stages = value.split(',').map(str::to_owned).collect();
            }
            "--scenario" => {
                let value = args.next().ok_or("--scenario needs a value")?;
                options.only = value.split(',').map(str::to_owned).collect();
            }
            "--keep" => options.keep = true,
            "--no-build" => options.no_build = true,
            other => return Err(format!("unknown option {other:?}")),
        }
    }
    if let Some(bad) = options
        .stages
        .iter()
        .find(|s| !STAGES.contains(&s.as_str()))
    {
        return Err(format!(
            "unknown stage {bad:?}; stages: {}",
            STAGES.join(", ")
        ));
    }
    Ok(options)
}

/// Entry point for `cargo xtask lms-conformance`.
pub fn run(args: impl Iterator<Item = String>) -> Result<(), String> {
    let options = parse(args)?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("xtask has no parent directory")?
        .to_path_buf();
    let out = root.join("target/lms-conformance");
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    // Artifacts (report, screenshots, stored data) are per run.
    if let Ok(entries) = std::fs::read_dir(&out) {
        for entry in entries.flatten() {
            if entry.path().is_file() {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    let player = out.join("player");
    if !options.no_build || !player.join("index.html").exists() {
        build_hook_player(&root, &player)?;
    }
    let scenarios = load_scenarios(&root, &options.only)?;
    let packages = out.join("packages");
    publish_all(&root, &player, &packages, &scenarios, &options.stages)?;

    let compose = Compose::new(&root, &packages, &options.stages);
    compose.up()?;
    let result = run_stages(&out, &compose, &scenarios, &options.stages);
    if !options.keep {
        compose.down();
    }
    let outcomes = result?;
    report(&out, &outcomes)
}

fn run_stages(
    out: &Path,
    compose: &Compose,
    scenarios: &[Scenario],
    stages: &[String],
) -> Result<Vec<Outcome>, String> {
    let webdriver = format!("http://127.0.0.1:{WEBDRIVER_PORT}");
    webdriver::wait_ready(&webdriver, Duration::from_secs(120))?;
    let run = Run {
        out: out.to_path_buf(),
        harness_in_net: "http://harness".to_owned(),
    };
    let mut outcomes = Vec::new();
    for stage in stages {
        match stage.as_str() {
            "lrsql" => wait_http(
                &format!("http://127.0.0.1:{LRS_PORT}/about"),
                Duration::from_secs(180),
                "lrsql",
            )?,
            "moodle" => moodle::wait_ready(MOODLE_PORT)?,
            "ilias" => ilias::wait_ready(ILIAS_PORT)?,
            _ => {}
        }
        let standards: &[&str] = if stage == "lrsql" {
            &["xapi"]
        } else {
            &["scorm12", "scorm2004"]
        };
        for scenario in scenarios {
            for &standard in standards {
                println!("lms-conformance: {stage} {} {standard}", scenario.name);
                let session = webdriver::Session::start(&webdriver)?;
                let outcome = match stage.as_str() {
                    "scorm-again" => scorm_again::run(&run, &session, scenario, standard),
                    "lrsql" => lrsql::run(
                        &run,
                        &session,
                        scenario,
                        &format!("http://127.0.0.1:{LRS_PORT}"),
                    ),
                    "moodle" => moodle::run(&run, &session, compose, scenario, standard),
                    "ilias" => ilias::run(&run, &session, compose, scenario, standard),
                    other => {
                        let mut outcome = Outcome::new(other, scenario, standard);
                        outcome.fail("stage", format!("stage {other} is not built yet"));
                        outcome
                    }
                };
                println!("  {}", if outcome.passed() { "ok" } else { "FAILED" });
                outcomes.push(outcome);
            }
        }
    }
    Ok(outcomes)
}

fn load_scenarios(root: &Path, only: &[String]) -> Result<Vec<Scenario>, String> {
    let mut scenarios = Vec::new();
    for (name, key, course_rel, inputs) in SCENARIOS {
        if !only.is_empty() && !only.iter().any(|o| o == name) {
            continue;
        }
        let course_path = root.join(course_rel);
        let text = std::fs::read_to_string(&course_path)
            .map_err(|e| format!("{}: {e}", course_path.display()))?;
        let course = Course::from_json(&text).map_err(|e| format!("{course_rel}: {e}"))?;
        let mut launches = Vec::new();
        let mut parsed = Vec::new();
        for rel in *inputs {
            let path = root.join(rel);
            let text =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let raw: Vec<Value> = serde_json::from_str(&text).map_err(|e| format!("{rel}: {e}"))?;
            let typed: Vec<Input> =
                serde_json::from_str(&text).map_err(|e| format!("{rel}: {e}"))?;
            launches.push(raw);
            parsed.push(typed);
        }
        scenarios.push(Scenario {
            name: (*name).to_owned(),
            course_key: (*key).to_owned(),
            course_path,
            course,
            launches,
            parsed,
        });
    }
    if scenarios.is_empty() {
        return Err("no scenario matches --scenario".into());
    }
    Ok(scenarios)
}

/// Build the web player with the test-only input hook into `dist`.
fn build_hook_player(root: &Path, dist: &Path) -> Result<(), String> {
    if dist.exists() {
        std::fs::remove_dir_all(dist).map_err(|e| format!("{}: {e}", dist.display()))?;
    }
    println!(
        "$ trunk build --release --features conformance-hook --dist {}",
        dist.display()
    );
    let built = Command::new("trunk")
        .args([
            "build",
            "--release",
            "--features",
            "conformance-hook",
            "--dist",
        ])
        .arg(dist)
        .current_dir(root.join("apps/coursecraft-player"))
        .status()
        .map_err(|e| format!("trunk: {e} (install with `cargo install trunk`)"))?;
    if !built.success() {
        return Err("trunk build failed".into());
    }
    let demo = dist.join("course.json");
    if demo.exists() {
        std::fs::remove_file(&demo).map_err(|e| format!("{}: {e}", demo.display()))?;
    }
    Ok(())
}

/// The package standards each stage needs.
fn standards_for(stages: &[String]) -> Vec<&'static str> {
    let mut standards = Vec::new();
    if stages.iter().any(|s| s != "lrsql") {
        standards.extend(["scorm12", "scorm2004"]);
    }
    if stages.iter().any(|s| s == "lrsql") {
        standards.push("xapi");
    }
    standards
}

fn publish_all(
    root: &Path,
    player: &Path,
    packages: &Path,
    scenarios: &[Scenario],
    stages: &[String],
) -> Result<(), String> {
    // Empty the folder but keep it: running containers bind-mount it.
    if let Ok(entries) = std::fs::read_dir(packages) {
        for entry in entries.flatten() {
            let path = entry.path();
            let removed = if path.is_dir() {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            };
            removed.map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    let zips = packages.join("zips");
    std::fs::create_dir_all(&zips).map_err(|e| format!("{}: {e}", zips.display()))?;
    let mut done = std::collections::BTreeSet::new();
    for scenario in scenarios {
        for standard in standards_for(stages) {
            let name = scenario.package(standard);
            if !done.insert(name.clone()) {
                continue;
            }
            let dir = packages.join(&name);
            let zip = zips.join(format!("{name}.zip"));
            let status = Command::new(env!("CARGO"))
                .current_dir(root)
                .args([
                    "run",
                    "-q",
                    "-p",
                    "coursecraft-cli",
                    "--",
                    "publish",
                    "--standard",
                    standard,
                ])
                .arg(&scenario.course_path)
                .arg("--player")
                .arg(player)
                .arg("--out-dir")
                .arg(&dir)
                .arg("-o")
                .arg(&zip)
                .status()
                .map_err(|e| format!("cargo: {e}"))?;
            if !status.success() {
                return Err(format!("publish failed for {name}"));
            }
        }
    }
    Ok(())
}

/// Wait until `url` answers HTTP at all (any status).
fn wait_http(url: &str, timeout: Duration, what: &str) -> Result<(), String> {
    let config = ureq::config::Config::builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(10)))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let started = std::time::Instant::now();
    println!("lms-conformance: waiting for {what}");
    loop {
        if agent.get(url).call().is_ok() {
            return Ok(());
        }
        if started.elapsed() > timeout {
            return Err(format!("{what} did not answer at {url} within {timeout:?}"));
        }
        std::thread::sleep(Duration::from_secs(3));
    }
}

/// The Docker Compose project for the chosen stages.
pub struct Compose {
    file: PathBuf,
    packages: PathBuf,
    profiles: Vec<&'static str>,
}

impl Compose {
    fn new(root: &Path, packages: &Path, stages: &[String]) -> Self {
        let mut profiles = vec!["fast"];
        for (stage, profile) in [("lrsql", "lrs"), ("moodle", "moodle"), ("ilias", "ilias")] {
            if stages.iter().any(|s| s == stage) {
                profiles.push(profile);
            }
        }
        Self {
            file: root.join(COMPOSE),
            packages: packages.to_path_buf(),
            profiles,
        }
    }

    fn command(&self) -> Command {
        let mut command = Command::new("docker");
        command.arg("compose").arg("-f").arg(&self.file);
        for profile in &self.profiles {
            command.args(["--profile", profile]);
        }
        command
            .env("CC_PACKAGES", &self.packages)
            .env("CC_WEBDRIVER_PORT", WEBDRIVER_PORT.to_string())
            .env("CC_HARNESS_PORT", HARNESS_PORT.to_string())
            .env("CC_LRS_PORT", LRS_PORT.to_string())
            .env("CC_MOODLE_PORT", MOODLE_PORT.to_string())
            .env("CC_ILIAS_PORT", ILIAS_PORT.to_string());
        command
    }

    /// Run a command in a service container as `user` (the web server's
    /// account, so files it creates stay writable for the LMS) and return
    /// its standard output.
    pub fn exec(&self, service: &str, user: &str, args: &[&str]) -> Result<String, String> {
        let output = self
            .command()
            .args(["exec", "-T", "-u", user, service])
            .args(args)
            .output()
            .map_err(|e| format!("docker: {e}"))?;
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        if output.status.success() {
            Ok(stdout)
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            Err(format!(
                "`{}` in {service} failed: {}{}",
                args.join(" "),
                stdout.trim(),
                stderr.trim()
            ))
        }
    }

    fn up(&self) -> Result<(), String> {
        println!("$ docker compose up ({})", self.profiles.join(", "));
        let status = self
            .command()
            .args(["up", "-d", "--build", "--remove-orphans"])
            .status()
            .map_err(|e| format!("docker: {e} (is Docker installed and running?)"))?;
        if status.success() {
            Ok(())
        } else {
            Err("docker compose up failed".into())
        }
    }

    fn down(&self) {
        println!("$ docker compose down");
        let _ = self
            .command()
            .args(["down", "-v", "--remove-orphans"])
            .status();
    }
}

fn report(out: &Path, outcomes: &[Outcome]) -> Result<(), String> {
    let failed = outcomes.iter().filter(|o| !o.passed()).count();
    let mut md = String::from("# LMS conformance report\n\n");
    md.push_str(&format!(
        "{} runs, {} passed, {failed} failed.\n\n| Stage | Scenario | Standard | Values compared | Result |\n|---|---|---|---|---|\n",
        outcomes.len(),
        outcomes.len() - failed
    ));
    for o in outcomes {
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            o.stage,
            o.scenario,
            o.standard,
            o.compared,
            if o.passed() { "✅" } else { "❌" }
        ));
    }
    for o in outcomes
        .iter()
        .filter(|o| !o.passed() || !o.notes.is_empty())
    {
        md.push_str(&format!(
            "\n## {} · {} · {}\n\n",
            o.stage, o.scenario, o.standard
        ));
        for (name, findings) in &o.checks {
            if findings.is_empty() {
                continue;
            }
            md.push_str(&format!("- **{name}**\n"));
            for finding in findings.iter().take(50) {
                md.push_str(&format!("  - {finding}\n"));
            }
        }
        for note in &o.notes {
            md.push_str(&format!("- {note}\n"));
        }
    }
    let json = json!(
        outcomes
            .iter()
            .map(|o| json!({
                "stage": o.stage,
                "scenario": o.scenario,
                "standard": o.standard,
                "passed": o.passed(),
                "compared": o.compared,
                "checks": o.checks.iter().map(|(n, f)| json!({"name": n, "findings": f})).collect::<Vec<_>>(),
                "notes": o.notes,
            }))
            .collect::<Vec<_>>()
    );
    let md_path = out.join("report.md");
    std::fs::write(&md_path, md).map_err(|e| format!("{}: {e}", md_path.display()))?;
    let json_path = out.join("report.json");
    std::fs::write(&json_path, json.to_string())
        .map_err(|e| format!("{}: {e}", json_path.display()))?;
    println!("lms-conformance: report in {}", md_path.display());
    if failed == 0 {
        Ok(())
    } else {
        Err(format!("{failed} of {} runs failed", outcomes.len()))
    }
}
