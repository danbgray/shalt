use crate::config::Config;
use crate::ledger::RunResult;
use crate::reports::read_report;
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

pub struct SuiteRun {
    pub results: HashMap<String, RunResult>,
    pub stdout: String,
    pub stderr: String,
    pub run_id: String,
    pub duration: f64,
    pub returncode: i32,
    pub harness_error: bool,
    pub collection_error: String,
}

pub fn harness_report(run: &SuiteRun) -> String {
    format!("{}\n{}", run.stderr, run.stdout)
}

fn failed_run(stderr: String) -> SuiteRun {
    SuiteRun {
        results: HashMap::new(),
        stdout: String::new(),
        stderr,
        run_id: "run-failed".into(),
        duration: 0.0,
        returncode: 1,
        harness_error: true,
        collection_error: String::new(),
    }
}

fn empty_run() -> SuiteRun {
    SuiteRun {
        results: HashMap::new(),
        stdout: String::new(),
        stderr: String::new(),
        run_id: chrono::Utc::now().format("run-%Y%m%d-%H%M%S").to_string(),
        duration: 0.0,
        returncode: 0,
        harness_error: false,
        collection_error: String::new(),
    }
}

fn is_step_source(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if name == "conftest.py" || name.starts_with('.') {
        return false;
    }
    matches!(
        path.extension().and_then(|s| s.to_str()),
        Some("py" | "rs" | "js" | "ts" | "jsx" | "tsx" | "java" | "rb" | "cs" | "go")
    )
}

pub fn steps_has_tests(steps: &Path) -> bool {
    !list_step_files_under(steps).is_empty()
}

/// Step-source files under `steps`, relative to `root` (e.g. `tests/shalt.rs`).
pub fn list_step_files(root: &Path, steps_rel: &str) -> Vec<String> {
    let steps = root.join(steps_rel);
    let root_c = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    list_step_files_under(&steps)
        .into_iter()
        .filter_map(|p| {
            let abs = p.canonicalize().ok()?;
            let rel = abs.strip_prefix(&root_c).ok()?;
            Some(rel.to_string_lossy().replace('\\', "/"))
        })
        .collect()
}

fn list_step_files_under(steps: &Path) -> Vec<std::path::PathBuf> {
    if !steps.exists() {
        return vec![];
    }
    if steps.is_file() {
        return if is_step_source(steps) {
            vec![steps.to_path_buf()]
        } else {
            vec![]
        };
    }
    let Ok(rd) = walkdir::WalkDir::new(steps)
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
    else {
        return vec![];
    };
    let mut out: Vec<_> = rd
        .into_iter()
        .filter(|e| {
            e.file_type().is_file()
                && is_step_source(e.path())
                && !e.path().components().any(|c| {
                    let s = c.as_os_str();
                    s == ".dup" || s == "dup-steps"
                })
        })
        .map(|e| e.into_path())
        .collect();
    out.sort();
    out
}

fn python_has_module(interp: &str, module: &str) -> bool {
    Command::new(interp)
        .args(["-c", &format!("import {module}")])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn pytest_interp(cmd: &str) -> &str {
    let first = cmd.split_whitespace().next().unwrap_or("python3");
    if first.ends_with("python") || first.ends_with("python3") || first.contains("python") {
        first
    } else {
        "python3"
    }
}

pub fn run_suite(root: &Path, cfg: &Config) -> SuiteRun {
    run_suite_with(root, cfg, &[])
}

fn shell_quote(s: &str) -> String {
    if s.is_empty() {
        return "''".into();
    }
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':' | '='))
    {
        return s.to_string();
    }
    format!("'{}'", s.replace('\'', "'\\''"))
}

pub fn run_suite_with(root: &Path, cfg: &Config, extra: &[String]) -> SuiteRun {
    let has_toml = root.join("shalt.toml").exists();
    if !has_toml && !root.join("spec").exists() {
        return failed_run(format!(
            "no shalt.toml in {}. Pass --root <project> or run `shalt init` first.",
            root.display()
        ));
    }
    let steps = root.join(&cfg.steps);
    let javascript = cfg.stack == "javascript" || cfg.command.contains("cucumber-js");
    let python = cfg.stack == "python" || cfg.command.contains("pytest");
    if (javascript || python) && !steps_has_tests(&steps) {
        return empty_run();
    }
    if javascript {
        let cucumber = root.join("node_modules/@cucumber/cucumber");
        if !cucumber.is_dir() && root.join("package.json").is_file() {
            let _ = Command::new("npm")
                .args(["install", "--no-fund", "--no-audit"])
                .current_dir(root)
                .output();
        }
    }
    if python {
        let interp = pytest_interp(&cfg.command);
        if !python_has_module(interp, "pytest_bdd") {
            return failed_run(format!(
                "the python stack needs pytest-bdd in the interpreter that runs [runner].command ({interp}).\n  {interp} -m pip install pytest pytest-bdd\n"
            ));
        }
    }
    let report = root.join(&cfg.report);
    if report.exists() {
        let _ = std::fs::remove_file(&report);
    }
    if let Some(parent) = report.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let started = Instant::now();
    let mut cmd_s = cfg.subst(&cfg.command, root);
    if cfg.uses_shell() && !extra.is_empty() {
        for a in extra {
            cmd_s.push(' ');
            cmd_s.push_str(&shell_quote(a));
        }
    }
    let mut cmd = if cfg.uses_shell() {
        let mut c = Command::new("sh");
        c.arg("-c").arg(&cmd_s);
        c
    } else {
        let mut parts = shell_words(&cmd_s);
        if parts.is_empty() {
            parts = vec!["false".into()];
        }
        let mut c = Command::new(&parts[0]);
        c.args(&parts[1..]);
        if !extra.is_empty() {
            c.args(extra);
        }
        c
    };
    cmd.current_dir(root);
    if javascript {
        let steps_name = cfg.steps.to_ascii_lowercase();
        if steps_name.ends_with(".ts") || steps_name.ends_with(".tsx") {
            let prev = std::env::var("NODE_OPTIONS").unwrap_or_default();
            if !prev.contains("experimental-strip-types") {
                let next = if prev.trim().is_empty() {
                    "--experimental-strip-types".to_string()
                } else {
                    format!("{prev} --experimental-strip-types")
                };
                cmd.env("NODE_OPTIONS", next);
            }
        }
    }
    if cfg.stack == "rust" || cfg.command.contains("cargo test") {
        cmd.env("SHALT_SPEC", root.join("spec"));
        if !cfg.env.contains_key("SHALT_REPORT") {
            cmd.env("SHALT_REPORT", root.join(&cfg.report));
        }
    }
    let mut pythonpath = vec![
        root.display().to_string(),
        root.join(&cfg.src).display().to_string(),
        root.join(".shalt").display().to_string(),
    ];
    if let Ok(existing) = std::env::var("PYTHONPATH") {
        if !existing.is_empty() {
            pythonpath.push(existing);
        }
    }
    cmd.env("PYTHONPATH", pythonpath.join(":"));
    for (k, v) in &cfg.env {
        cmd.env(k, cfg.subst(v, root));
    }
    let output = cmd.output();
    let duration = started.elapsed().as_secs_f64();
    match output {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return SuiteRun {
                results: HashMap::new(),
                stdout: String::new(),
                stderr: format!("runner command not found: {e}. Check [runner].command in shalt.toml."),
                run_id: "run-failed".into(),
                duration: 0.0,
                returncode: 127,
                harness_error: true,
                collection_error: String::new(),
            };
        }
        Err(e) => {
            return SuiteRun {
                results: HashMap::new(),
                stdout: String::new(),
                stderr: e.to_string(),
                run_id: "run-failed".into(),
                duration,
                returncode: 1,
                harness_error: true,
                collection_error: String::new(),
            };
        }
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).chars().rev().take(8000).collect::<String>().chars().rev().collect::<String>();
            let stderr = String::from_utf8_lossy(&out.stderr).chars().rev().take(4000).collect::<String>().chars().rev().collect::<String>();
            let rc = out.status.code().unwrap_or(1);
            let results = read_report(&report, &cfg.format);
            let mut collection_error = String::new();
            if results.is_empty() && rc != 0 {
                let combo = format!("{stdout}{stderr}");
                collection_error = combo.chars().rev().take(3000).collect::<String>().chars().rev().collect();
            }
            SuiteRun {
                results,
                stdout,
                stderr,
                run_id: chrono::Utc::now().format("run-%Y%m%d-%H%M%S").to_string(),
                duration: (duration * 100.0).round() / 100.0,
                returncode: rc,
                harness_error: rc == 3 || rc == 4,
                collection_error,
            }
        }
    }
}

fn shell_words(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    for c in s.chars() {
        match c {
            '"' => in_q = !in_q,
            ' ' if !in_q => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

pub fn failure_digest(run: &SuiteRun, allowed: Option<&std::collections::HashSet<String>>, limit: usize) -> String {
    let mut parts = Vec::new();
    for (rid, r) in &run.results {
        if let Some(a) = allowed {
            if !a.contains(rid) {
                continue;
            }
        }
        if r.outcome == "failed" {
            parts.push(format!("--- {rid} ({}) ---\n{}", r.nodeid, r.detail.chars().take(1500).collect::<String>()));
        }
        if parts.len() >= limit {
            break;
        }
    }
    if parts.is_empty() {
        parts.push("no visible failing scenario detail available".into());
    }
    parts.join("\n\n")
}

#[allow(dead_code)]
fn _timeout_unused() -> Duration {
    Duration::from_secs(1)
}
