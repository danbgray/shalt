//! Headless gates for an external agent (Hermes). No model calls.

use crate::bindings::{load_step_defs, scenario_is_bound};
use crate::config::{path_in_any_zone, zone_names_file, Config};
use crate::integrity::iter_files;
use crate::ledger::{Ledger, GREEN, ORPHAN};
use crate::runner::run_suite;
use crate::spec::{load_specs, spec_write_error, stamp_rids};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const START_FILE: &str = ".shalt/hermes-start.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TreeSnap {
    pub files: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GateReport {
    pub ok: bool,
    pub command: String,
    pub problems: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub out_of_zone: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub green: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<usize>,
}

impl GateReport {
    pub fn print_json(&self) {
        println!("{}", serde_json::to_string(self).unwrap_or_else(|_| "{}".into()));
    }
}

fn skip_rel(rel: &str) -> bool {
    rel == ".git"
        || rel.starts_with(".git/")
        || rel == "node_modules"
        || rel.starts_with("node_modules/")
        || rel == "target"
        || rel.starts_with("target/")
        || rel.contains("/node_modules/")
        || rel.contains("/target/")
        || rel == ".shalt"
        || rel.starts_with(".shalt/")
        || rel == "Cargo.lock"
        || rel.ends_with("/Cargo.lock")
        || rel == "package-lock.json"
        || rel == "npm-shrinkwrap.json"
}

pub fn tree_snapshot(root: &Path) -> TreeSnap {
    let mut files = BTreeMap::new();
    for (p, is_link) in iter_files(root) {
        let rel = p
            .strip_prefix(root)
            .unwrap_or(&p)
            .to_string_lossy()
            .replace('\\', "/");
        if skip_rel(&rel) {
            continue;
        }
        let val = if is_link {
            format!(
                "symlink:{}",
                std::fs::read_link(&p)
                    .map(|t| t.display().to_string())
                    .unwrap_or_default()
            )
        } else {
            crate::spec::file_hash(&p).unwrap_or_default()
        };
        files.insert(rel, val);
    }
    TreeSnap { files }
}

pub fn start(root: &Path) -> Result<GateReport, String> {
    let snap = tree_snapshot(root);
    let path = root.join(START_FILE);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let raw = serde_json::to_string_pretty(&snap).map_err(|e| e.to_string())?;
    std::fs::write(&path, raw).map_err(|e| e.to_string())?;
    Ok(GateReport {
        ok: true,
        command: "start".into(),
        problems: Vec::new(),
        out_of_zone: Vec::new(),
        green: None,
        total: None,
    })
}

fn load_start(root: &Path) -> Result<TreeSnap, String> {
    let path = root.join(START_FILE);
    let raw = std::fs::read_to_string(&path)
        .map_err(|_| "no start snapshot — run `shalt start` first".to_string())?;
    serde_json::from_str(&raw).map_err(|e| e.to_string())
}

pub fn allowed_write_zones(cfg: &Config) -> Vec<String> {
    let mut zones = vec!["spec".into(), "contract".into()];
    for role in ["stepwright", "implementer"] {
        for z in cfg.write_zones_for(role) {
            if !zones.iter().any(|x| x == &z) {
                zones.push(z);
            }
        }
    }
    for z in cfg.steps_roots.iter().chain(cfg.src_roots.iter()) {
        if !zones.iter().any(|x| x == z) {
            zones.push(z.clone());
        }
    }
    zones
}

fn changed_paths(before: &TreeSnap, after: &TreeSnap) -> Vec<String> {
    let mut keys: BTreeSet<String> = before.files.keys().cloned().collect();
    keys.extend(after.files.keys().cloned());
    keys.into_iter()
        .filter(|k| before.files.get(k) != after.files.get(k))
        .collect()
}

pub fn check(root: &Path) -> Result<GateReport, String> {
    let cfg = Config::load(root)?;
    let before = load_start(root)?;
    let after = tree_snapshot(root);
    let allowed = allowed_write_zones(&cfg);
    let mut out_of_zone = Vec::new();
    for rel in changed_paths(&before, &after) {
        if !path_in_any_zone(&rel, &allowed) {
            out_of_zone.push(rel);
        }
    }
    let ok = out_of_zone.is_empty();
    let problems = if ok {
        Vec::new()
    } else {
        vec![format!(
            "writes outside implementer/stepwright/spec/contract zones: {}",
            out_of_zone.join(", ")
        )]
    };
    Ok(GateReport {
        ok,
        command: "check".into(),
        problems,
        out_of_zone,
        green: None,
        total: None,
    })
}

fn slug_epic(request: &str) -> String {
    let title = request
        .lines()
        .next()
        .unwrap_or("feature")
        .trim()
        .trim_start_matches("Add ")
        .trim_start_matches("add ");
    let epic = crate::narrative::slug(title, "feature");
    epic.split('-').next().unwrap_or("feature").to_string()
}

/// Deterministic Gherkin Hermes can keep or rewrite. Always playable.
pub fn spec_template(request: &str) -> String {
    let title = request
        .lines()
        .next()
        .unwrap_or("Requested behaviour")
        .trim()
        .trim_start_matches("Add ")
        .trim_start_matches("add ");
    let title = if title.is_empty() {
        "Requested behaviour"
    } else {
        title
    };
    let epic = slug_epic(request);
    format!(
        "@epic:{epic}\nFeature: {title}\n  Scenario: {title}\n    When the actor requests \"{title}\"\n    Then the product shows \"{title}\"\n    #observe: {title} is visible on the product surface\n"
    )
}

pub fn write_spec_template(root: &Path, request: &str) -> Result<GateReport, String> {
    std::fs::create_dir_all(root.join("spec")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(root.join("contract")).map_err(|e| e.to_string())?;
    let epic = slug_epic(request);
    let rel = format!("spec/{epic}.feature");
    let body = spec_template(request);
    if let Some(err) = spec_write_error(&rel, &body) {
        return Err(err);
    }
    std::fs::write(root.join(&rel), body).map_err(|e| e.to_string())?;
    let contract = root.join("contract/interface.md");
    if !contract.is_file() {
        std::fs::write(
            &contract,
            format!("# Interface\n\nPublic surface for `{request}`.\n"),
        )
        .map_err(|e| e.to_string())?;
    }
    let _ = stamp_rids(&root.join("spec"));
    Ok(GateReport {
        ok: true,
        command: "spec".into(),
        problems: Vec::new(),
        out_of_zone: Vec::new(),
        green: None,
        total: None,
    })
}

pub fn validate_spec(root: &Path) -> GateReport {
    let mut problems = Vec::new();
    let spec = root.join("spec");
    let Ok(rd) = std::fs::read_dir(&spec) else {
        problems.push("spec/ is missing".into());
        return GateReport {
            ok: false,
            command: "spec-validate".into(),
            problems,
            out_of_zone: Vec::new(),
            green: None,
            total: None,
        };
    };
    let mut any = false;
    for ent in rd.flatten() {
        let p = ent.path();
        if p.extension().and_then(|s| s.to_str()) != Some("feature") {
            continue;
        }
        any = true;
        let rel = format!(
            "spec/{}",
            p.file_name().and_then(|s| s.to_str()).unwrap_or("feature")
        );
        let text = std::fs::read_to_string(&p).unwrap_or_default();
        if let Some(err) = spec_write_error(&rel, &text) {
            problems.push(format!("{rel}: {err}"));
        }
        if !text.contains("#observe:") {
            problems.push(format!("{rel}: every Then needs an #observe: line"));
        }
    }
    if !any {
        problems.push("no spec/*.feature files".into());
    }
    if let Err(e) = load_specs(&spec, false) {
        problems.push(format!("spec does not parse: {}", e.message()));
    }
    GateReport {
        ok: problems.is_empty(),
        command: "spec-validate".into(),
        problems,
        out_of_zone: Vec::new(),
        green: None,
        total: None,
    }
}

fn spec_lock_present(led: &Ledger) -> bool {
    led.spec_lock
        .as_object()
        .map(|o| !o.is_empty())
        .unwrap_or(false)
}

pub fn verify(root: &Path) -> Result<GateReport, String> {
    let cfg = Config::load(root)?;
    let mut problems = Vec::new();
    let _ = stamp_rids(&root.join("spec"));
    let features = load_specs(&root.join("spec"), false).map_err(|e| e.message())?;
    if features.iter().all(|f| f.scenarios.is_empty()) {
        problems.push("no scenarios in spec/".into());
    }
    let mut led = Ledger::load(&root.join(".shalt/ledger.json")).unwrap_or_default();
    led.sync_spec(&features);
    if !spec_lock_present(&led) {
        problems.push("spec is not approved — run `shalt approve --yes`".into());
    }
    let defs = load_step_defs(root);
    if defs.is_empty() {
        problems.push("no step definitions in the test zone".into());
    } else if defs.iter().all(|d| d.stub) {
        problems.push("every step body is still a stub".into());
    }
    for f in &features {
        for s in &f.scenarios {
            if !scenario_is_bound(f, s, &defs) {
                let rid = s.rid.clone().unwrap_or_default();
                problems.push(format!("unbound or stub scenario: {rid} {}", s.name));
            }
        }
    }
    let run = run_suite(root, &cfg);
    let blocked = if run.harness_error || !run.collection_error.is_empty() {
        crate::runner::harness_report(&run)
    } else {
        String::new()
    };
    led.apply_run(&run.results, &run.run_id, &blocked);
    let _ = led.save(&root.join(".shalt/ledger.json"));
    let total = led
        .entries
        .values()
        .filter(|e| e.status != ORPHAN)
        .count();
    let green = led
        .entries
        .values()
        .filter(|e| e.status == GREEN)
        .count();
    if green < total {
        problems.push(format!("{green}/{total} scenarios green"));
    }
    if !blocked.is_empty() && run.results.is_empty() {
        problems.push(format!(
            "test harness failed: {}",
            blocked.chars().take(240).collect::<String>()
        ));
    }
    let mut out_of_zone = Vec::new();
    if root.join(START_FILE).is_file() {
        match check(root) {
            Ok(c) => {
                if !c.ok {
                    problems.extend(c.problems);
                    out_of_zone = c.out_of_zone;
                }
            }
            Err(e) => problems.push(e),
        }
    }
    let _ = zone_names_file(root, &cfg.steps);
    Ok(GateReport {
        ok: problems.is_empty(),
        command: "verify".into(),
        problems,
        out_of_zone,
        green: Some(green),
        total: Some(total),
    })
}

pub fn start_path(root: &Path) -> PathBuf {
    root.join(START_FILE)
}

/// JSON helper for tests.
pub fn report_value(r: &GateReport) -> serde_json::Value {
    json!(r)
}
