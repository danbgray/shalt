use crate::config::Config;
use crate::integrity::{
    diff_snap, iter_files, snapshot, GuardedTurn, IntegrityViolation,
};
use crate::spec::{load_specs, strip_holdouts};
use crate::Backend;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum RoleError {
    Integrity(IntegrityViolation),
    Other(String),
}

impl std::fmt::Display for RoleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RoleError::Integrity(e) => write!(f, "{e}"),
            RoleError::Other(s) => write!(f, "{s}"),
        }
    }
}
impl std::error::Error for RoleError {}
impl From<IntegrityViolation> for RoleError {
    fn from(e: IntegrityViolation) -> Self {
        RoleError::Integrity(e)
    }
}
impl From<std::io::Error> for RoleError {
    fn from(e: std::io::Error) -> Self {
        RoleError::Other(e.to_string())
    }
}

#[derive(Debug)]
pub struct RoleResult {
    pub role: String,
    pub transcript: String,
    pub wrote: Vec<String>,
    pub removed: Vec<String>,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
}

fn copy_meta(root: &Path, stage: &Path, name: &str) -> std::io::Result<()> {
    let src = root.join(name);
    if src.is_file() {
        fs::copy(&src, stage.join(name))?;
    }
    Ok(())
}

fn copy_rel(root: &Path, stage: &Path, rel: &str) -> std::io::Result<()> {
    let src = root.join(rel);
    if !src.is_file() {
        return Ok(());
    }
    let tgt = stage.join(rel);
    if let Some(parent) = tgt.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(&src, &tgt)?;
    Ok(())
}

/// Files a focused stepwright turn may see. Other step files stay off the stage.
pub fn focused_stepwright_rels(root: &Path, focus: &str) -> Vec<String> {
    let cfg = Config::load(root).unwrap_or_default();
    let mut out = Vec::new();
    if root.join("shalt.toml").is_file() {
        out.push("shalt.toml".into());
    }
    if root.join("Cargo.toml").is_file() {
        out.push("Cargo.toml".into());
    }
    if let Ok(features) = load_specs(&root.join("spec"), false) {
        for f in features {
            if crate::bindings::journey_of(&f) == focus {
                let file = f.file.replace('\\', "/");
                let rel = if file.starts_with("spec/") {
                    file
                } else {
                    format!("spec/{file}")
                };
                if root.join(&rel).is_file() {
                    out.push(rel);
                }
            }
        }
    }
    if cfg.stack == "javascript" {
        for steps_root in &cfg.steps_roots {
            if crate::config::zone_names_file(root, steps_root) {
                if root.join(steps_root).is_file() {
                    out.push(steps_root.clone());
                }
                continue;
            }
            let world = format!("{}/world.js", steps_root.trim_end_matches('/'));
            if root.join(&world).is_file() {
                out.push(world);
            }
            let steps = format!("{}/{focus}.steps.js", steps_root.trim_end_matches('/'));
            if root.join(&steps).is_file() {
                out.push(steps);
            }
        }
        let fill = crate::config::step_fill_rel(&cfg, focus);
        if root.join(&fill).is_file() && !out.iter().any(|p| p == &fill) {
            out.push(fill);
        }
    } else {
        for steps_root in &cfg.steps_roots {
            let harness = format!("{}/shalt.rs", steps_root.trim_end_matches('/'));
            if root.join(&harness).is_file() {
                out.push(harness);
            }
        }
        if root.join("tests/shalt.rs").is_file()
            && !out.iter().any(|p| p == "tests/shalt.rs")
        {
            out.push("tests/shalt.rs".into());
        }
    }
    if root.join("contract/interface.md").is_file() {
        out.push("contract/interface.md".into());
    }
    out
}

fn stage_for(
    root: &Path,
    role: &str,
    stage: &Path,
    hide_holdouts: bool,
    cfg: &Config,
    focus_journey: &str,
) -> std::io::Result<()> {
    fs::create_dir_all(stage)?;
    copy_meta(root, stage, "shalt.toml")?;
    copy_meta(root, stage, "Cargo.toml")?;
    copy_meta(root, stage, "package.json")?;
    if role == "stepwright" && !focus_journey.trim().is_empty() {
        for rel in focused_stepwright_rels(root, focus_journey) {
            if rel == "shalt.toml" || rel == "Cargo.toml" {
                continue;
            }
            copy_rel(root, stage, &rel)?;
        }
        let ft = root.join(".shalt/fill-target.json");
        if ft.is_file() {
            let dest = stage.join(".shalt/fill-target.json");
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            let _ = fs::copy(&ft, &dest);
        }
        if hide_holdouts {
            let spec = stage.join("spec");
            if spec.exists() {
                for (p, is_link) in iter_files(&spec) {
                    if is_link {
                        continue;
                    }
                    if p.extension().and_then(|s| s.to_str()) == Some("feature") {
                        let raw = fs::read_to_string(&p)?;
                        fs::write(&p, strip_holdouts(&raw))?;
                    }
                }
            }
        }
        return Ok(());
    }
    let mut zones = cfg.read_zones_for(role);
    for z in cfg.write_zones_for(role) {
        if !zones.contains(&z) {
            zones.push(z);
        }
    }
    zones.sort();
    zones.dedup();
    for z in &zones {
        stage_zone(root, stage, z)?;
    }
    if hide_holdouts {
        let spec = stage.join("spec");
        if spec.exists() {
            for (p, is_link) in iter_files(&spec) {
                if is_link {
                    continue;
                }
                if p.extension().and_then(|s| s.to_str()) == Some("feature") {
                    let raw = fs::read_to_string(&p)?;
                    fs::write(&p, strip_holdouts(&raw))?;
                }
            }
        }
    }
    Ok(())
}

fn stage_zone(root: &Path, stage: &Path, zone: &str) -> std::io::Result<()> {
    if zone.contains('*') {
        for (p, is_link) in iter_files(root) {
            if is_link {
                continue;
            }
            let rel = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            if !crate::config::path_in_zone(&rel, zone) {
                continue;
            }
            let tgt = stage.join(&rel);
            if let Some(parent) = tgt.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&p, &tgt)?;
        }
        return Ok(());
    }
    let src = root.join(zone);
    if src.is_file() {
        if let Some(parent) = stage.join(zone).parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(&src, stage.join(zone))?;
        return Ok(());
    }
    if zone_is_file(root, zone) {
        if let Some(parent) = stage.join(zone).parent() {
            fs::create_dir_all(parent)?;
        }
        return Ok(());
    }
    fs::create_dir_all(stage.join(zone))?;
    if !src.exists() {
        return Ok(());
    }
    for (p, is_link) in iter_files(&src) {
        if is_link {
            continue;
        }
        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if name.contains(".thumb.") || name.ends_with(".thumb.svg") || name == ".DS_Store" {
            continue;
        }
        let rel = p.strip_prefix(&src).unwrap();
        let tgt = stage.join(zone).join(rel);
        if let Some(parent) = tgt.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(&p, &tgt)?;
    }
    Ok(())
}

fn stage_offences(stage: &Path, role: &str, cfg: &Config) -> HashMap<String, Vec<String>> {
    let allowed = cfg.write_zones_for(role);
    let readable = cfg.read_zones_for(role);
    let mut offences: HashMap<String, Vec<String>> = HashMap::new();
    for (p, is_link) in iter_files(stage) {
        let rel_path = p.strip_prefix(stage).unwrap();
        let rel = rel_path.to_string_lossy().replace('\\', "/");
        let top = rel_path
            .components()
            .next()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .unwrap_or_else(|| "<stage root>".into());
        if rel == "shalt.toml" || rel == "Cargo.toml" {
            continue;
        }
        // package.json is readable metadata, not a write zone.
        if rel == "package.json" {
            continue;
        }
        // `.shalt/` is harness state. Focused stepwright stages fill-target.json
        // so the writer can see which scenario to bind. Presence is not a write.
        if top == ".shalt" {
            continue;
        }
        if is_link {
            let target = fs::read_link(&p)
                .map(|t| t.display().to_string())
                .unwrap_or_default();
            offences
                .entry("symlink".into())
                .or_default()
                .push(format!("{rel} -> {target}"));
            continue;
        }
        if crate::config::path_in_any_zone(&rel, &allowed)
            || crate::config::path_in_any_zone(&rel, &readable)
        {
            continue;
        }
        offences
            .entry(top)
            .or_default()
            .push(rel);
    }
    offences
}

fn zone_is_file(root: &Path, zone: &str) -> bool {
    let p = root.join(zone);
    if p.is_file() {
        return true;
    }
    if p.is_dir() {
        return false;
    }
    Path::new(zone)
        .extension()
        .and_then(|s| s.to_str())
        .map(|ext| !ext.is_empty())
        .unwrap_or(false)
}

fn zone_files(root: &Path, zone: &str) -> HashMap<String, PathBuf> {
    let mut out = HashMap::new();
    if zone.contains('*') {
        for (p, is_link) in iter_files(root) {
            if is_link {
                continue;
            }
            let rel = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            if crate::config::path_in_zone(&rel, zone) {
                out.insert(rel, p);
            }
        }
        return out;
    }
    let dir = root.join(zone);
    if dir.is_file() {
        out.insert(zone.to_string(), dir);
        return out;
    }
    for (p, is_link) in iter_files(&dir) {
        if is_link {
            continue;
        }
        let rel = p
            .strip_prefix(root)
            .unwrap_or(&p)
            .to_string_lossy()
            .replace('\\', "/");
        out.insert(rel, p);
    }
    out
}

fn mirror_back(stage: &Path, root: &Path, zones: &[&str]) -> std::io::Result<(Vec<String>, Vec<String>)> {
    let mut wrote = Vec::new();
    let mut removed = Vec::new();
    for z in zones {
        if !z.contains('*') && !zone_is_file(root, z) {
            fs::create_dir_all(root.join(z))?;
        }
        let staged = zone_files(stage, z);
        let present = zone_files(root, z);
        let mut staged_keys: Vec<_> = staged.keys().cloned().collect();
        staged_keys.sort();
        for rel in staged_keys {
            let p = &staged[&rel];
            let tgt = root.join(&rel);
            if let Some(parent) = tgt.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(p, &tgt)?;
            wrote.push(rel);
        }
        let mut present_keys: Vec<_> = present.keys().cloned().collect();
        present_keys.sort();
        for rel in present_keys {
            if !staged.contains_key(&rel) {
                fs::remove_file(&present[&rel])?;
                removed.push(rel);
            }
        }
    }
    Ok((wrote, removed))
}

fn allowed_focused_writes(cfg: &Config, focus: &str) -> Vec<String> {
    let mut v = vec![crate::config::step_fill_rel(cfg, focus)];
    if let Some(writes) = cfg.role_write.get("stepwright") {
        for z in writes {
            if z != "contract" && !v.iter().any(|x| x == z) {
                v.push(z.clone());
            }
        }
    }
    if cfg.stack == "javascript" {
        for steps in &cfg.steps_roots {
            if !crate::config::zone_names_file_guess_pub(steps) {
                let p = format!("{}/{focus}.steps.js", steps.trim_end_matches('/'));
                if !v.iter().any(|x| x == &p) {
                    v.push(p);
                }
            }
        }
    } else {
        for steps in &cfg.steps_roots {
            let p = format!("{}/shalt.rs", steps.trim_end_matches('/'));
            if !v.iter().any(|x| x == &p) {
                v.push(p);
            }
        }
        if v.is_empty() {
            v.push("tests/shalt.rs".into());
        }
    }
    v
}

pub fn run_role(
    root: &Path,
    role: &str,
    prompt: &str,
    backend: &mut dyn Backend,
    hide_holdouts: bool,
) -> Result<RoleResult, RoleError> {
    run_role_focused(root, role, prompt, backend, hide_holdouts, "")
}

pub fn run_role_focused(
    root: &Path,
    role: &str,
    prompt: &str,
    backend: &mut dyn Backend,
    hide_holdouts: bool,
    focus_journey: &str,
) -> Result<RoleResult, RoleError> {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let cfg = Config::load(&root).unwrap_or_default();
    let parent = tempfile::Builder::new().prefix("shalt-stage-").tempdir()?;
    let stage = parent.path().join(role);
    stage_for(&root, role, &stage, hide_holdouts, &cfg, focus_journey)?;
    let writes = cfg.write_zones_for(role);
    let reads = cfg.read_zones_for(role);
    let mut all = reads.clone();
    for z in &writes {
        if !all.contains(z) {
            all.push(z.clone());
        }
    }
    let zone_refs: Vec<&str> = all.iter().map(|s| s.as_str()).collect();
    let before = snapshot(&stage, &zone_refs);
    let shalt_before = snapshot(&stage, &[".shalt"]);
    let pkg_before = std::fs::read(stage.join("package.json")).ok();
    let backup = tempfile::Builder::new().prefix("shalt-backup-").tempdir()?;
    let guard = GuardedTurn::enter(&root, role, backup.path())?;
    let transcript = backend.run(role, prompt, &stage).map_err(RoleError::Other)?;
    let (prompt_tokens, completion_tokens) = backend.usage();

    let mut offences = stage_offences(&stage, role, &cfg);
    let d = diff_snap(&before, &snapshot(&stage, &zone_refs));
    for z in &reads {
        if !writes.iter().any(|w| w == z) {
            if let Some(ch) = d.get(z) {
                if !ch.is_empty() {
                    offences.entry(z.clone()).or_default().extend(ch.clone());
                }
            }
        }
    }
    if role == "stepwright" && !focus_journey.trim().is_empty() {
        let allow = allowed_focused_writes(&cfg, focus_journey);
        for z in &writes {
            if let Some(ch) = d.get(z) {
                for rel in ch {
                    let norm = rel.replace('\\', "/");
                    let allowed_focus = allow.iter().any(|a| {
                        a == &norm || norm.ends_with(&format!("/{a}")) || norm == *a
                    });
                    if !allowed_focus {
                        offences.entry("focus".into()).or_default().push(norm);
                    }
                }
            }
        }
    }
    let pkg_after = std::fs::read(stage.join("package.json")).ok();
    if pkg_before != pkg_after {
        offences
            .entry("package.json".into())
            .or_default()
            .push("package.json".into());
    }
    let shalt_after = snapshot(&stage, &[".shalt"]);
    let shalt_diff = diff_snap(&shalt_before, &shalt_after);
    if let Some(ch) = shalt_diff.get(".shalt") {
        if !ch.is_empty() {
            offences
                .entry(".shalt".into())
                .or_default()
                .extend(ch.clone());
        }
    }
    if !offences.is_empty() {
        drop(guard);
        return Err(RoleError::Integrity(IntegrityViolation {
            role: role.to_string(),
            offences,
        }));
    }
    let write_refs: Vec<&str> = writes.iter().map(|s| s.as_str()).collect();
    let (wrote, removed) = mirror_back(&stage, &root, &write_refs)?;
    guard.commit()?;
    Ok(RoleResult {
        role: role.to_string(),
        transcript,
        wrote,
        removed,
        prompt_tokens,
        completion_tokens,
    })
}
