use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const CONFIG_NAME: &str = "shalt.toml";
pub const FORMATS: &[&str] = &["shalt", "cucumber-json", "cucumber-messages"];

#[derive(Debug, Clone)]
pub struct Preset {
    pub label: &'static str,
    pub command: &'static str,
    pub format: &'static str,
    pub report: &'static str,
    pub src: &'static str,
    pub steps: &'static str,
    pub note: &'static str,
}

/// Product default. Supported stacks: rust and javascript.
pub const DEFAULT_STACK: &str = "rust";

/// Support order. rust and javascript are first-class. Other cucumber-family
/// presets still *run*; python is next, then the rest.
pub const STACK_SUPPORT_ORDER: &[&str] = &[
    "rust",
    "javascript",
    "python",
    "go",
    "java",
    "ruby",
    "dotnet",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackSupport {
    /// We write prompts, scaffold, and stand behind this stack.
    Supported,
    /// Next in line. Preset exists; we do not treat failures as product bugs yet.
    Next,
    /// Should run if the toolchain is present. Not supported.
    Later,
}

pub fn stack_support(stack: &str) -> Option<StackSupport> {
    match stack {
        "rust" | "javascript" => Some(StackSupport::Supported),
        "python" => Some(StackSupport::Next),
        "go" | "java" | "ruby" | "dotnet" => Some(StackSupport::Later),
        _ => None,
    }
}

pub fn stack_is_set(stack: &str) -> bool {
    let s = stack.trim();
    !s.is_empty() && preset(s).is_some()
}

pub fn stack_support_note(stack: &str) -> Option<&'static str> {
    match stack_support(stack)? {
        StackSupport::Supported => None,
        StackSupport::Next => Some(
            "python is next after rust and javascript. The preset should run; it is not the supported stack yet.",
        ),
        StackSupport::Later => Some(
            "rust and javascript are the supported stacks. This preset should run if the toolchain is present; it is not supported yet.",
        ),
    }
}

pub fn preset(stack: &str) -> Option<Preset> {
    Some(match stack {
        "rust" => Preset {
            label: "Rust",
            command: "cargo test --test shalt",
            format: "cucumber-json",
            report: ".shalt/cucumber.json",
            src: "src",
            steps: "tests",
            note: "Report path via [runner].env SHALT_REPORT.",
        },
        "javascript" => Preset {
            label: "JavaScript",
            command: "npx cucumber-js {spec} --import {steps}/**/*.js --format message:{report}",
            format: "cucumber-messages",
            report: ".shalt/messages.ndjson",
            src: "src",
            steps: "steps",
            note: "Needs Node. cucumber-js ESM; report via cucumber-messages.",
        },
        "python" => Preset {
            label: "Python",
            command: "{python} -m pytest -q --no-header -p shalt_report {steps}",
            format: "shalt",
            report: ".shalt/last_run.json",
            src: "src",
            steps: "steps",
            note: "After rust and javascript. Should run; not supported yet.",
        },
        "go" => Preset {
            label: "Go",
            command: "godog run --format=cucumber --paths={spec} > {report}",
            format: "cucumber-json",
            report: ".shalt/cucumber.json",
            src: "internal",
            steps: "features",
            note: "Should run; not supported yet.",
        },
        "java" => Preset {
            label: "Java",
            command: "mvn -q test -Dcucumber.features={spec} -Dcucumber.plugin=json:{report}",
            format: "cucumber-json",
            report: "target/cucumber.json",
            src: "src/main/java",
            steps: "src/test/java",
            note: "Should run; not supported yet.",
        },
        "ruby" => Preset {
            label: "Ruby",
            command: "bundle exec cucumber {spec} -r {steps} --format json --out {report}",
            format: "cucumber-json",
            report: ".shalt/cucumber.json",
            src: "lib",
            steps: "features/step_definitions",
            note: "Should run; not supported yet.",
        },
        "dotnet" => Preset {
            label: ".NET",
            command: "dotnet test -- Reqnroll.Output.Cucumber={report}",
            format: "cucumber-json",
            report: ".shalt/cucumber.json",
            src: "src",
            steps: "Tests",
            note: "Should run; not supported yet.",
        },
        _ => return None,
    })
}

#[derive(Debug, Clone)]
pub struct Config {
    pub command: String,
    pub format: String,
    pub report: String,
    pub src: String,
    pub steps: String,
    /// All implementation roots. `src` is the first entry.
    pub src_roots: Vec<String>,
    /// All test/step roots. `steps` is the first entry.
    pub steps_roots: Vec<String>,
    /// Optional per-role write roots or globs from `[zones.<role>]`.
    pub role_write: HashMap<String, Vec<String>>,
    /// Optional per-role read roots or globs from `[zones.<role>]`.
    pub role_read: HashMap<String, Vec<String>>,
    pub stack: String,
    pub name: String,
    pub timeout: u64,
    pub env: HashMap<String, String>,
    /// Yolo empty/non-answers retry this many times before parking for a human.
    pub guess_tries: u32,
    /// HTTP timeout for model calls. 0 means pick from the backend URL.
    pub model_timeout: u64,
    /// When false, Play skips mockups and UX. Default true.
    pub ui: bool,
}

impl Default for Config {
    fn default() -> Self {
        let p = preset(DEFAULT_STACK).unwrap();
        Self {
            command: p.command.into(),
            format: p.format.into(),
            report: p.report.into(),
            src: p.src.into(),
            steps: p.steps.into(),
            src_roots: vec![p.src.into()],
            steps_roots: vec![p.steps.into()],
            role_write: HashMap::new(),
            role_read: HashMap::new(),
            stack: DEFAULT_STACK.into(),
            name: String::new(),
            timeout: 900,
            env: HashMap::new(),
            guess_tries: 5,
            model_timeout: 0,
            ui: true,
        }
    }
}

#[derive(Deserialize, Default)]
struct Raw {
    #[serde(default)]
    project: HashMap<String, String>,
    #[serde(default)]
    runner: RunnerRaw,
    #[serde(default)]
    zones: Option<toml::Value>,
    #[serde(default)]
    ask: AskRaw,
    #[serde(default)]
    model: ModelRaw,
    #[serde(default)]
    ui: UiRaw,
}

#[derive(Deserialize, Default)]
struct UiRaw {
    surface: Option<String>,
    enabled: Option<bool>,
}

#[derive(Deserialize, Default)]
struct ModelRaw {
    timeout: Option<u64>,
}

#[derive(Deserialize, Default)]
struct RoleZoneRaw {
    #[serde(default)]
    write: Option<StringOrList>,
    #[serde(default)]
    read: Option<StringOrList>,
}

#[derive(Deserialize, Clone)]
#[serde(untagged)]
enum StringOrList {
    One(String),
    Many(Vec<String>),
}

impl StringOrList {
    fn into_vec(self) -> Vec<String> {
        match self {
            StringOrList::One(s) => vec![s],
            StringOrList::Many(v) => v,
        }
        .into_iter()
        .map(|s| normalize_zone(&s))
        .filter(|s| !s.is_empty())
        .collect()
    }
}

fn normalize_zone(s: &str) -> String {
    s.trim().trim_start_matches("./").trim_end_matches('/').replace('\\', "/")
}

pub fn zone_names_file(root: &Path, zone: &str) -> bool {
    let p = root.join(zone);
    if p.is_file() {
        return true;
    }
    // A configured path with an extension is a file zone even when a mistaken
    // directory of that name exists (`applyReassign.test.ts/`).
    if Path::new(zone)
        .extension()
        .and_then(|s| s.to_str())
        .map(|ext| !ext.is_empty())
        .unwrap_or(false)
    {
        return true;
    }
    if p.is_dir() {
        return false;
    }
    false
}

/// True when config or the spec says this slice has no UI surface.
pub fn ui_disabled(root: &Path) -> bool {
    if let Ok(cfg) = Config::load(root) {
        if !cfg.ui {
            return true;
        }
    }
    spec_says_no_ui(root)
}

pub fn spec_says_no_ui(root: &Path) -> bool {
    let spec = root.join("spec");
    let Ok(rd) = std::fs::read_dir(&spec) else {
        return false;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        if p.extension().and_then(|s| s.to_str()) != Some("feature") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&p) else {
            continue;
        };
        let low = text.to_ascii_lowercase();
        if low.contains("@no-ui")
            || low.contains("no ui")
            || low.contains("there is no user interface")
            || low.contains("kind: none")
            || low.contains("kind=none")
        {
            return true;
        }
    }
    false
}

/// Step file the stepwright must fill. A configured write-zone file wins.
pub fn step_fill_rel(cfg: &Config, journey: &str) -> String {
    if let Some(zones) = cfg.role_write.get("stepwright") {
        if let Some(file) = zones.iter().find(|z| {
            z.ends_with(".steps.js") || z.ends_with("shalt.rs") || (z.ends_with(".js") && !z.ends_with("world.js"))
        }) {
            return file.clone();
        }
        if let Some(dir) = zones
            .iter()
            .find(|z| *z != "contract" && !z.contains('*') && !z.ends_with(".md"))
        {
            if cfg.stack == "javascript" {
                return format!("{}/{journey}.steps.js", dir.trim_end_matches('/'));
            }
            return format!("{}/shalt.rs", dir.trim_end_matches('/'));
        }
    }
    if cfg.stack == "javascript" {
        if zone_names_file_guess(&cfg.steps) {
            return cfg.steps.clone();
        }
        format!("{}/{journey}.steps.js", cfg.steps.trim_end_matches('/'))
    } else {
        format!("{}/shalt.rs", cfg.steps.trim_end_matches('/'))
    }
}

pub fn zone_names_file_guess_pub(zone: &str) -> bool {
    zone_names_file_guess(zone)
}

fn zone_names_file_guess(zone: &str) -> bool {
    Path::new(zone)
        .extension()
        .and_then(|s| s.to_str())
        .map(|ext| !ext.is_empty())
        .unwrap_or(false)
}

fn rewrite_zone_roots(root: &Path, cfg: &Config) -> Result<(), String> {
    let path = root.join(CONFIG_NAME);
    let mut text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let src = zone_toml_value(cfg.src_roots.clone());
    let steps = zone_toml_value(cfg.steps_roots.clone());
    if let Some(i) = text.find("[zones]") {
        let rest = &text[i..];
        let end = rest[7..]
            .find("\n[")
            .map(|n| i + 7 + n)
            .unwrap_or(text.len());
        let block = format!("[zones]\nsteps = {steps}\nsrc = {src}\n");
        text.replace_range(i..end, &block);
        std::fs::write(&path, text).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn zone_toml_value(roots: Vec<String>) -> String {
    if roots.len() == 1 {
        format!("\"{}\"", roots[0])
    } else {
        let inner = roots
            .iter()
            .map(|r| format!("\"{r}\""))
            .collect::<Vec<_>>()
            .join(", ");
        format!("[{inner}]")
    }
}

fn zone_list_from_value(v: &toml::Value) -> Vec<String> {
    match v {
        toml::Value::String(s) => {
            let n = normalize_zone(s);
            if n.is_empty() {
                Vec::new()
            } else {
                vec![n]
            }
        }
        toml::Value::Array(items) => items
            .iter()
            .filter_map(|i| i.as_str())
            .map(normalize_zone)
            .filter(|s| !s.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

#[derive(Deserialize, Default)]
struct AskRaw {
    guess_tries: Option<u32>,
}

#[derive(Deserialize, Default)]
struct RunnerRaw {
    command: Option<String>,
    format: Option<String>,
    report: Option<String>,
    timeout: Option<u64>,
    #[serde(default)]
    env: HashMap<String, String>,
}

pub fn guess_tries_for(root: &Path) -> u32 {
    if let Ok(s) = std::env::var("SHALT_ASK_GUESS_TRIES") {
        if let Ok(n) = s.parse::<u32>() {
            if n > 0 {
                return n;
            }
        }
    }
    Config::load(root)
        .map(|c| c.guess_tries)
        .unwrap_or(5)
        .max(1)
}

impl Config {
    pub fn load(root: &Path) -> Result<Self, String> {
        let path = root.join(CONFIG_NAME);
        if !path.exists() {
            let mut cfg = Self::default();
            let stack = detect_stack(root);
            if let Some(p) = preset(stack) {
                cfg.command = p.command.into();
                cfg.format = p.format.into();
                cfg.report = p.report.into();
                cfg.src = p.src.into();
                cfg.steps = p.steps.into();
                cfg.stack = stack.into();
            }
            let (src_roots, steps_roots) = infer_zone_roots(root, "");
            if !src_roots.is_empty() {
                cfg.src = src_roots[0].clone();
                cfg.src_roots = src_roots;
            }
            if !steps_roots.is_empty() {
                cfg.steps = steps_roots[0].clone();
                cfg.steps_roots = steps_roots;
            }
            return Ok(cfg);
        }
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let raw: Raw = toml::from_str(&text).map_err(|e| e.to_string())?;
        let mut cfg = Self::default();
        if let Some(s) = raw.project.get("stack") {
            cfg.stack = s.clone();
            if let Some(p) = preset(s) {
                cfg.command = p.command.into();
                cfg.format = p.format.into();
                cfg.report = p.report.into();
                cfg.src = p.src.into();
                cfg.steps = p.steps.into();
            }
        }
        if let Some(c) = raw.runner.command {
            cfg.command = c;
        }
        if let Some(f) = raw.runner.format {
            cfg.format = f;
        }
        if let Some(r) = raw.runner.report {
            cfg.report = r;
        }
        if let Some(z) = &raw.zones {
            apply_zones_table(&mut cfg, z);
        }
        if let Some(n) = raw.project.get("name") {
            cfg.name = n.clone();
        }
        if let Some(t) = raw.runner.timeout {
            cfg.timeout = t;
        }
        if let Some(n) = raw.ask.guess_tries {
            if n > 0 {
                cfg.guess_tries = n;
            }
        }
        if let Some(t) = raw.model.timeout {
            if t > 0 {
                cfg.model_timeout = t;
            }
        }
        if raw.ui.enabled == Some(false)
            || raw
                .ui
                .surface
                .as_deref()
                .map(|s| {
                    let s = s.trim().to_ascii_lowercase();
                    s == "none" || s == "no" || s == "false"
                })
                .unwrap_or(false)
        {
            cfg.ui = false;
        }
        if let Some(s) = raw.project.get("ui") {
            let s = s.trim().to_ascii_lowercase();
            if s == "none" || s == "false" || s == "no" {
                cfg.ui = false;
            }
        }
        cfg.env = raw.runner.env;
        if !FORMATS.contains(&cfg.format.as_str()) {
            return Err(format!(
                "unknown runner format {:?} in {CONFIG_NAME}; expected one of {}",
                cfg.format,
                FORMATS.join(", ")
            ));
        }
        if cfg.src_roots.is_empty() {
            cfg.src_roots = vec![cfg.src.clone()];
        }
        if cfg.steps_roots.is_empty() {
            cfg.steps_roots = vec![cfg.steps.clone()];
        }
        Ok(cfg)
    }

    pub fn write_zones_for(&self, role: &str) -> Vec<String> {
        if let Some(z) = self.role_write.get(role) {
            if !z.is_empty() {
                return z.clone();
            }
        }
        crate::integrity::write_zones(role, &self.steps, &self.src)
            .into_iter()
            .flat_map(|z| expand_role_zone(self, role, &z, true))
            .collect()
    }

    pub fn read_zones_for(&self, role: &str) -> Vec<String> {
        if let Some(z) = self.role_read.get(role) {
            if !z.is_empty() {
                return z.clone();
            }
        }
        crate::integrity::read_zones(role, &self.steps, &self.src)
            .into_iter()
            .flat_map(|z| expand_role_zone(self, role, &z, false))
            .collect()
    }

    pub fn all_zone_roots(&self) -> Vec<String> {
        let mut all: Vec<String> = crate::integrity::ALL_ZONES
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        all.extend(self.src_roots.iter().cloned());
        all.extend(self.steps_roots.iter().cloned());
        for v in self.role_write.values().chain(self.role_read.values()) {
            all.extend(v.iter().cloned());
        }
        all.sort();
        all.dedup();
        all
    }

    pub fn placeholders(&self, root: &Path) -> HashMap<String, String> {
        HashMap::from([
            ("spec".into(), root.join("spec").display().to_string()),
            ("steps".into(), root.join(&self.steps).display().to_string()),
            ("src".into(), root.join(&self.src).display().to_string()),
            ("report".into(), root.join(&self.report).display().to_string()),
            ("root".into(), root.display().to_string()),
            ("python".into(), python_venv_bin(root).display().to_string()),
        ])
    }

    pub fn subst(&self, s: &str, root: &Path) -> String {
        let ph = self.placeholders(root);
        let mut out = s.to_string();
        for (k, v) in ph {
            out = out.replace(&format!("{{{k}}}"), &v);
        }
        if zone_names_file(root, &self.steps) {
            let file = root.join(&self.steps).display().to_string();
            for ext in ["js", "ts", "mjs", "cjs"] {
                let glob = format!("{}/**/*.{ext}", root.join(&self.steps).display());
                out = out.replace(&glob, &file);
            }
        }
        if self.stack == "rust" {
            out = rewrite_rust_test_command(&out, &self.steps);
        }
        out
    }

    pub fn uses_shell(&self) -> bool {
        self.command.contains('|') || self.command.contains('>') || self.command.contains("&&")
    }
}

/// Point `cargo test --test shalt` at a configured test file such as
/// `crates/split/tests/counter_pay.rs`.
pub fn rewrite_rust_test_command(command: &str, steps: &str) -> String {
    let Some((manifest, test_name)) = rust_test_target(steps) else {
        return command.to_string();
    };
    if !command.contains("cargo test") {
        return command.to_string();
    }
    let mut out = command.to_string();
    if let Some(m) = manifest {
        if !out.contains("--manifest-path") {
            out = out.replacen("cargo test", &format!("cargo test --manifest-path {m}"), 1);
        }
    }
    if out.contains("--test ") {
        if let Ok(re) = regex::Regex::new(r"--test\s+\S+") {
            out = re.replace(&out, format!("--test {test_name}")).into_owned();
        }
    } else {
        out = format!("{out} --test {test_name}");
    }
    out
}

pub fn rust_test_target(steps: &str) -> Option<(Option<String>, String)> {
    let s = steps.replace('\\', "/");
    let path = Path::new(&s);
    let parent = path.parent()?;
    if path.extension().and_then(|e| e.to_str()) == Some("rs")
        && parent.file_name().and_then(|n| n.to_str()) == Some("tests")
    {
        let name = path.file_stem()?.to_str()?.to_string();
        let crate_dir = parent.parent()?;
        let manifest = if crate_dir.as_os_str().is_empty() || crate_dir == Path::new(".") {
            None
        } else {
            Some(format!("{}/Cargo.toml", crate_dir.display()).replace('\\', "/"))
        };
        return Some((manifest, name));
    }
    None
}

pub fn write_config(root: &Path, stack: &str, name: &str) -> Result<Preset, String> {
    let p = preset(stack).ok_or_else(|| format!("unknown stack {stack:?}"))?;
    let env_block = if stack == "rust" || stack == "python" {
        "\n[runner.env]\nSHALT_REPORT = \"{report}\"\n"
    } else {
        ""
    };
    let name = if name.is_empty() {
        root.file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "project".into())
    } else {
        name.to_string()
    };
    let src_toml = zone_toml_value(vec![p.src.to_string()]);
    let steps_toml = zone_toml_value(vec![p.steps.to_string()]);
    let body = format!(
        r#"# shalt workspace configuration
[project]
name = "{name}"
stack = "{stack}"

[zones]
steps = {steps}
src = {src}

[runner]
command = "{command}"
format = "{format}"
report = "{report}"
timeout = 900
{env_block}
[ui]
editor = ""
color = "auto"
"#,
        steps = steps_toml,
        src = src_toml,
        command = p.command,
        format = p.format,
        report = p.report,
    );
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    std::fs::write(root.join(CONFIG_NAME), body).map_err(|e| e.to_string())?;
    Ok(p)
}

fn src_has_ext(root: &Path, ext: &str) -> bool {
    let src = root.join("src");
    let Ok(rd) = std::fs::read_dir(&src) else {
        return false;
    };
    rd.flatten().any(|e| {
        e.path()
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.eq_ignore_ascii_case(ext))
            .unwrap_or(false)
    })
}

fn file_looks_like_shalt_stub(body: &str) -> bool {
    let t = body.trim();
    t.is_empty()
        || t.contains("The implementer writes this zone")
        || t.contains("not implemented:")
        || t == "export {};"
        || t.ends_with("export {};")
        || t.contains("Application crate. The implementer writes this zone")
        || t.contains("Application module. The implementer writes this zone")
}

fn skip_walk_dir(name: &str) -> bool {
    matches!(
        name,
        ".git" | "node_modules" | "target" | ".shalt" | "dist" | "build" | ".venv" | "venv"
    )
}

fn walk_named_dirs(root: &Path, names: &[&str], max_depth: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(meta) = std::fs::symlink_metadata(&p) else {
                continue;
            };
            if !meta.is_dir() {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if skip_walk_dir(&name) {
                continue;
            }
            if names.iter().any(|n| *n == name) {
                if let Ok(rel) = p.strip_prefix(root) {
                    let s = rel.to_string_lossy().replace('\\', "/");
                    if !s.is_empty() {
                        out.push(s);
                    }
                }
            }
            if depth + 1 < max_depth {
                stack.push((p, depth + 1));
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

fn hint_paths(hint: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in hint.split(|c: char| c.is_whitespace() || c == ',' || c == ';' || c == '"' || c == '\'')
    {
        let t = raw.trim().trim_matches(|c| c == '`' || c == '(' || c == ')');
        if t.contains('/') && !t.starts_with("http") {
            let n = normalize_zone(t);
            if !n.is_empty() {
                out.push(n);
            }
        }
    }
    out
}

/// Infer implementation and test roots from a monorepo layout and optional slice paths.
pub fn infer_zone_roots(root: &Path, hint: &str) -> (Vec<String>, Vec<String>) {
    let mut src = walk_named_dirs(root, &["src"], 5);
    let mut steps = walk_named_dirs(root, &["tests", "steps", "test"], 5);
    for p in hint_paths(hint) {
        let candidate = root.join(&p);
        if candidate.is_dir() {
            if p.contains("/src") || p.ends_with("src") || p.contains("/shop/") {
                src.push(p.clone());
            }
            if p.contains("test") || p.contains("steps") {
                steps.push(p);
            }
        } else if let Some(parent) = Path::new(&p).parent() {
            let parent = parent.to_string_lossy().replace('\\', "/");
            if root.join(&parent).is_dir() {
                if p.contains("test") {
                    steps.push(parent);
                } else {
                    src.push(parent);
                }
            }
        }
    }
    src.sort();
    src.dedup();
    steps.sort();
    steps.dedup();
    if src.is_empty() && root.join("src").is_dir() {
        src.push("src".into());
    }
    (src, steps)
}

pub fn glob_match(pattern: &str, rel: &str) -> bool {
    let pattern = normalize_zone(pattern);
    let rel = rel.replace('\\', "/");
    glob_match_inner(&pattern, &rel)
}

fn glob_match_inner(pattern: &str, rel: &str) -> bool {
    if pattern == "**" || pattern == rel {
        return true;
    }
    if !pattern.contains('*') {
        return rel == pattern || rel.starts_with(&format!("{pattern}/"));
    }
    let p: Vec<&str> = pattern.split('/').collect();
    let r: Vec<&str> = rel.split('/').collect();
    glob_segs(&p, &r)
}

fn glob_segs(pat: &[&str], rel: &[&str]) -> bool {
    if pat.is_empty() {
        return rel.is_empty();
    }
    if pat[0] == "**" {
        if glob_segs(&pat[1..], rel) {
            return true;
        }
        return !rel.is_empty() && glob_segs(pat, &rel[1..]);
    }
    if rel.is_empty() {
        return false;
    }
    if glob_seg(pat[0], rel[0]) {
        return glob_segs(&pat[1..], &rel[1..]);
    }
    false
}

fn glob_seg(pat: &str, text: &str) -> bool {
    if pat == "*" {
        return true;
    }
    if !pat.contains('*') {
        return pat == text;
    }
    let parts: Vec<&str> = pat.split('*').collect();
    let mut rest = text;
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        if i == 0 {
            if !rest.starts_with(part) {
                return false;
            }
            rest = &rest[part.len()..];
        } else if i == parts.len() - 1 {
            return rest.ends_with(part);
        } else if let Some(idx) = rest.find(part) {
            rest = &rest[idx + part.len()..];
        } else {
            return false;
        }
    }
    true
}

pub fn path_in_zone(rel: &str, zone: &str) -> bool {
    glob_match(zone, &rel.replace('\\', "/"))
}

pub fn path_in_any_zone(rel: &str, zones: &[String]) -> bool {
    zones.iter().any(|z| path_in_zone(rel, z))
}

fn expand_role_zone(cfg: &Config, role: &str, zone: &str, write: bool) -> Vec<String> {
    if zone == cfg.src || zone == "src" {
        if !cfg.src_roots.is_empty() {
            return cfg.src_roots.clone();
        }
    }
    if zone == cfg.steps || zone == "steps" || zone == "tests" {
        if !cfg.steps_roots.is_empty() {
            return cfg.steps_roots.clone();
        }
    }
    let _ = (role, write);
    vec![zone.to_string()]
}

fn apply_zones_table(cfg: &mut Config, zones: &toml::Value) {
    let Some(table) = zones.as_table() else {
        return;
    };
    if let Some(v) = table.get("src") {
        let list = zone_list_from_value(v);
        if !list.is_empty() {
            cfg.src = list[0].clone();
            cfg.src_roots = list;
        }
    }
    if let Some(v) = table.get("steps") {
        let list = zone_list_from_value(v);
        if !list.is_empty() {
            cfg.steps = list[0].clone();
            cfg.steps_roots = list;
        }
    }
    for role in [
        "author",
        "designer",
        "stepwright",
        "implementer",
        "auditor",
        "code_auditor",
        "human",
    ] {
        let Some(v) = table.get(role) else {
            continue;
        };
        if let Ok(raw) = v.clone().try_into::<RoleZoneRaw>() {
            if let Some(w) = raw.write {
                cfg.role_write.insert(role.into(), w.into_vec());
            }
            if let Some(r) = raw.read {
                cfg.role_read.insert(role.into(), r.into_vec());
            }
        }
    }
}

/// True when product roots already hold code that Shalt did not stub.
pub fn existing_product(root: &Path) -> bool {
    let cfg = Config::load(root).unwrap_or_default();
    let mut roots = cfg.src_roots.clone();
    if roots.is_empty() {
        roots.push(cfg.src.clone());
    }
    for rel in roots {
        if product_dir_has_code(&root.join(&rel)) {
            return true;
        }
    }
    false
}

fn product_dir_has_code(src: &Path) -> bool {
    if !src.is_dir() {
        return false;
    }
    let mut stack = vec![src.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(meta) = std::fs::symlink_metadata(&p) else {
                continue;
            };
            if meta.is_dir() {
                stack.push(p);
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if name == ".gitkeep" || name.ends_with(".md") {
                continue;
            }
            // Shalt's JS harness writes these. They are not evidence of a
            // pre-existing product.
            if name == "store.js" || name == "server.js" {
                continue;
            }
            let body = std::fs::read_to_string(&p).unwrap_or_default();
            if !file_looks_like_shalt_stub(&body) {
                return true;
            }
        }
    }
    false
}

/// Greenfield Play filled nothing: `src/` is missing or still a Shalt stub.
pub fn src_unbuilt(root: &Path) -> bool {
    !existing_product(root)
}

fn nested_has_file(root: &Path, name: &str, max_depth: usize) -> bool {
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        if dir.join(name).is_file() {
            return true;
        }
        if depth >= max_depth {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                let n = e.file_name().to_string_lossy().into_owned();
                if !skip_walk_dir(&n) {
                    stack.push((p, depth + 1));
                }
            }
        }
    }
    false
}

fn nested_src_has_ext(root: &Path, ext: &str) -> bool {
    let (srcs, _) = infer_zone_roots(root, "");
    for rel in srcs {
        let dir = root.join(rel);
        let mut stack = vec![dir];
        while let Some(cur) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&cur) else {
                continue;
            };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    let n = e.file_name().to_string_lossy().into_owned();
                    if !skip_walk_dir(&n) {
                        stack.push(p);
                    }
                    continue;
                }
                if p.extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.eq_ignore_ascii_case(ext))
                    .unwrap_or(false)
                {
                    return true;
                }
            }
        }
    }
    false
}

pub fn detect_stack(root: &Path) -> &'static str {
    let js_src = src_has_ext(root, "js")
        || src_has_ext(root, "mjs")
        || src_has_ext(root, "cjs")
        || nested_src_has_ext(root, "js")
        || nested_src_has_ext(root, "mjs");
    let rust_src = root.join("src/lib.rs").is_file()
        || root.join("src/main.rs").is_file()
        || nested_src_has_ext(root, "rs");
    let has_pkg = root.join("package.json").exists() || nested_has_file(root, "package.json", 4);
    let has_cargo = root.join("Cargo.toml").exists() || nested_has_file(root, "Cargo.toml", 4);
    if has_pkg && (js_src || !has_cargo) {
        "javascript"
    } else if has_cargo && (rust_src || !js_src) {
        "rust"
    } else if has_pkg {
        "javascript"
    } else if has_cargo {
        "rust"
    } else if root.join("go.mod").exists() {
        "go"
    } else if root.join("pom.xml").exists() || root.join("build.gradle").exists() {
        "java"
    } else if root.join("Gemfile").exists() {
        "ruby"
    } else {
        "rust"
    }
}

const PLAY_BASE: &str = ".shalt/play-base.json";

pub fn snapshot_product(root: &Path) -> Result<(), String> {
    let cfg = Config::load(root).unwrap_or_default();
    let mut files = HashMap::new();
    for zone in cfg.src_roots.iter().chain(cfg.steps_roots.iter()) {
        collect_zone_hashes(root, zone, &mut files);
    }
    let path = root.join(PLAY_BASE);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let raw = serde_json::to_string_pretty(&files).map_err(|e| e.to_string())?;
    std::fs::write(path, raw).map_err(|e| e.to_string())
}

fn collect_zone_hashes(root: &Path, zone: &str, files: &mut HashMap<String, String>) {
    if zone.contains('*') {
        for (p, is_link) in crate::integrity::iter_files(root) {
            if is_link {
                continue;
            }
            let rel = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            if path_in_zone(&rel, zone) {
                files.insert(rel, crate::spec::file_hash(&p).unwrap_or_default());
            }
        }
        return;
    }
    let dir = root.join(zone);
    if dir.is_file() {
        files.insert(
            zone.to_string(),
            crate::spec::file_hash(&dir).unwrap_or_default(),
        );
        return;
    }
    for (p, is_link) in crate::integrity::iter_files(&dir) {
        if is_link {
            continue;
        }
        let rel = p
            .strip_prefix(root)
            .unwrap_or(&p)
            .to_string_lossy()
            .replace('\\', "/");
        files.insert(rel, crate::spec::file_hash(&p).unwrap_or_default());
    }
}

pub fn product_unchanged_since_play(root: &Path) -> Option<bool> {
    let path = root.join(PLAY_BASE);
    let raw = std::fs::read_to_string(&path).ok()?;
    let before: HashMap<String, String> = serde_json::from_str(&raw).ok()?;
    let cfg = Config::load(root).unwrap_or_default();
    let mut after = HashMap::new();
    for zone in cfg.src_roots.iter().chain(cfg.steps_roots.iter()) {
        collect_zone_hashes(root, zone, &mut after);
    }
    Some(before == after)
}

/// Scaffold shalt files without clobbering an existing repo's source or config.
pub fn ensure_workspace(root: &Path, stack: &str, name: &str) -> Result<Preset, String> {
    let had_config = root.join(CONFIG_NAME).exists();
    let preset = if had_config {
        preset(stack).ok_or_else(|| format!("unknown stack {stack:?}"))?
    } else {
        write_config(root, stack, name)?
    };
    let mut cfg = Config::load(root).unwrap_or_default();
    // User-set [zones] win. Inference only fills gaps on a fresh wrap, or
    // when the configured src root is missing and the file still has the
    // preset default (`src` / `tests`).
    let zones_are_preset_default = cfg.src_roots == vec![cfg.src.clone()]
        && (cfg.src == "src" || cfg.src == "src/main/java")
        && (cfg.steps == "steps" || cfg.steps == "tests");
    let nested_layout = !root.join("src").is_dir()
        || infer_zone_roots(root, "")
            .0
            .iter()
            .any(|s| s.contains('/'));
    let fill_gaps = nested_layout
        && (!had_config || (zones_are_preset_default && !root.join(&cfg.src).exists()));
    if fill_gaps {
        let (src_roots, steps_roots) = infer_zone_roots(root, "");
        if !src_roots.is_empty() {
            cfg.src = src_roots[0].clone();
            cfg.src_roots = src_roots;
        }
        if !steps_roots.is_empty() {
            cfg.steps = steps_roots[0].clone();
            cfg.steps_roots = steps_roots;
        }
        let _ = rewrite_zone_roots(root, &cfg);
    }
    for d in ["spec", "contract", ".shalt"] {
        std::fs::create_dir_all(root.join(d)).map_err(|e| e.to_string())?;
    }
    for steps in &cfg.steps_roots {
        if !steps.contains('*') && !zone_names_file(root, steps) {
            std::fs::create_dir_all(root.join(steps)).map_err(|e| e.to_string())?;
        }
    }
    let any_src = cfg.src_roots.iter().any(|s| root.join(s).exists());
    if !any_src && !cfg.src.contains('*') && !zone_names_file(root, &cfg.src) {
        std::fs::create_dir_all(root.join(&cfg.src)).map_err(|e| e.to_string())?;
    }
    if stack == "python" {
        write_python_reporter(root)?;
        write_python_requirements(root, false)?;
        ignore_venv(root)?;
    }
    if !existing_product(root) {
        if stack == "rust" {
            write_rust_scaffold(root, name, false)?;
        }
        if stack == "javascript" {
            write_js_scaffold(root, name, false)?;
        }
    }
    let gi = root.join(".shalt/.gitignore");
    if !gi.exists() {
        std::fs::write(&gi, "stage/\nbackup/\nlast_run.json\nmessages.ndjson\ncucumber.json\n")
            .map_err(|e| e.to_string())?;
    }
    let led = root.join(".shalt/ledger.json");
    if !led.exists() {
        crate::ledger::Ledger::default()
            .save(&led)
            .map_err(|e| e.to_string())?;
    }
    Ok(preset)
}

pub fn init_workspace(root: &Path, stack: &str, name: &str) -> Result<Preset, String> {
    let preset = write_config(root, stack, name)?;
    let cfg = Config::load(root).unwrap_or_default();
    for d in ["spec", "contract", ".shalt"] {
        std::fs::create_dir_all(root.join(d)).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(root.join(&cfg.steps)).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(root.join(&cfg.src)).map_err(|e| e.to_string())?;
    if stack == "python" {
        write_python_reporter(root)?;
        write_python_requirements(root, true)?;
        ignore_venv(root)?;
    }
    if stack == "rust" {
        write_rust_scaffold(root, name, false)?;
    }
    if stack == "javascript" {
        write_js_scaffold(root, name, false)?;
    }
    std::fs::write(
        root.join(".shalt/.gitignore"),
        "stage/\nbackup/\nlast_run.json\nmessages.ndjson\ncucumber.json\n",
    )
    .map_err(|e| e.to_string())?;
    crate::ledger::Ledger::default()
        .save(&root.join(".shalt/ledger.json"))
        .map_err(|e| e.to_string())?;
    Ok(preset)
}

/// Spec + plan only. No language, no Cargo.toml. Pick a stack before Play writes tests.
pub fn init_plan_workspace(root: &Path, name: &str) -> Result<(), String> {
    let name = if name.is_empty() {
        root.file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "project".into())
    } else {
        name.to_string()
    };
    let body = format!(
        r#"# shalt workspace configuration
[project]
name = "{name}"
stack = ""

[zones]
steps = "tests"
src = "src"
"#
    );
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    std::fs::write(root.join(CONFIG_NAME), body).map_err(|e| e.to_string())?;
    for d in ["spec", "contract", ".shalt"] {
        std::fs::create_dir_all(root.join(d)).map_err(|e| e.to_string())?;
    }
    std::fs::write(
        root.join(".shalt/.gitignore"),
        "stage/\nbackup/\nlast_run.json\nmessages.ndjson\ncucumber.json\n",
    )
    .map_err(|e| e.to_string())?;
    crate::ledger::Ledger::default()
        .save(&root.join(".shalt/ledger.json"))
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn python_venv_bin(root: &Path) -> PathBuf {
    if cfg!(windows) {
        root.join(".venv").join("Scripts").join("python.exe")
    } else {
        root.join(".venv").join("bin").join("python")
    }
}

pub const PYTHON_REQUIREMENTS: &str = "pytest>=8\npytest-bdd>=8\n";

fn write_python_requirements(root: &Path, overwrite: bool) -> Result<(), String> {
    let req = root.join("requirements.txt");
    if overwrite || !req.exists() {
        std::fs::write(&req, PYTHON_REQUIREMENTS).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn ignore_venv(root: &Path) -> Result<(), String> {
    let gi = root.join(".gitignore");
    let extra = ".venv/\n";
    if gi.exists() {
        let cur = std::fs::read_to_string(&gi).map_err(|e| e.to_string())?;
        if !cur.lines().any(|l| l.trim() == ".venv/" || l.trim() == ".venv") {
            std::fs::write(&gi, cur + extra).map_err(|e| e.to_string())?;
        }
    } else {
        std::fs::write(&gi, extra).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn crate_name(name: &str) -> String {
    let mut s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    while s.starts_with('-') {
        s.remove(0);
    }
    if s.is_empty() || s.as_bytes()[0].is_ascii_digit() {
        s = format!("app-{s}");
    }
    s
}

fn rust_cargo_toml(crate_name: &str) -> String {
    format!(
        r#"[package]
name = "{crate_name}"
version = "0.1.0"
edition = "2021"

[dev-dependencies]
cucumber = {{ version = "0.23", features = ["output-json"] }}
futures = "0.3"

[[test]]
name = "shalt"
harness = false
"#
    )
}

fn write_rust_scaffold(root: &Path, name: &str, overwrite: bool) -> Result<(), String> {
    let raw = if name.is_empty() {
        root.file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "app".into())
    } else {
        name.to_string()
    };
    let crate_name = crate_name(&raw);
    let cargo = root.join("Cargo.toml");
    if overwrite || !cargo.exists() {
        std::fs::write(&cargo, rust_cargo_toml(&crate_name)).map_err(|e| e.to_string())?;
    }
    let lib = root.join("src/lib.rs");
    if overwrite || !lib.exists() {
        std::fs::create_dir_all(root.join("src")).map_err(|e| e.to_string())?;
        std::fs::write(&lib, "//! Application crate. The implementer writes this zone.\n")
            .map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(root.join("tests")).map_err(|e| e.to_string())?;
    Ok(())
}

fn js_package_json(name: &str) -> String {
    format!(
        r#"{{
  "name": "{name}",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "scripts": {{
    "test": "cucumber-js"
  }},
  "devDependencies": {{
    "@cucumber/cucumber": "^11"
  }}
}}
"#
    )
}

fn write_js_scaffold(root: &Path, name: &str, overwrite: bool) -> Result<(), String> {
    let raw = if name.is_empty() {
        root.file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "app".into())
    } else {
        name.to_string()
    };
    let pkg_name = crate_name(&raw);
    let pkg = root.join("package.json");
    if overwrite || !pkg.exists() {
        std::fs::write(&pkg, js_package_json(&pkg_name)).map_err(|e| e.to_string())?;
    }
    let index = root.join("src/index.js");
    if overwrite || !index.exists() {
        std::fs::create_dir_all(root.join("src")).map_err(|e| e.to_string())?;
        std::fs::write(
            &index,
            "/** Application module. The implementer writes this zone. */\nexport {};\n",
        )
        .map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(root.join("steps")).map_err(|e| e.to_string())?;
    ignore_node_modules(root)?;
    Ok(())
}

fn ignore_node_modules(root: &Path) -> Result<(), String> {
    let gi = root.join(".gitignore");
    let extra = "node_modules/\n";
    if gi.exists() {
        let cur = std::fs::read_to_string(&gi).map_err(|e| e.to_string())?;
        if !cur
            .lines()
            .any(|l| l.trim() == "node_modules/" || l.trim() == "node_modules")
        {
            std::fs::write(&gi, cur + extra).map_err(|e| e.to_string())?;
        }
    } else {
        std::fs::write(&gi, extra).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct StackChoice {
    pub id: &'static str,
    pub label: &'static str,
    pub support: &'static str,
}

pub fn stack_choices() -> Vec<StackChoice> {
    STACK_SUPPORT_ORDER
        .iter()
        .filter_map(|id| {
            let p = preset(id)?;
            let support = match stack_support(id)? {
                StackSupport::Supported => "supported",
                StackSupport::Next => "next",
                StackSupport::Later => "later",
            };
            Some(StackChoice {
                id,
                label: p.label,
                support,
            })
        })
        .collect()
}

#[derive(Debug, Clone, Serialize)]
pub struct RestackReport {
    pub from: String,
    pub to: String,
    pub removed: Vec<String>,
    pub label: String,
    pub note: String,
}

const RUST_CONTRACT_STUB: &str = "# Public API\n\n\
The implementer writes `src/`. Step definitions import only this surface.\n\
This workspace is Rust — do not invent a Python package.\n";

const JS_CONTRACT_STUB: &str = "# Public API\n\n\
The implementer writes `src/`. Step definitions import only this surface.\n\
This workspace is JavaScript (cucumber-js, ESM) — do not invent a Python package or a Rust crate.\n";

/// Change the build language. Spec and plan stay. Leftover files from the old
/// stack (Python `steps/`, pytest contract, …) are removed. Does not Play.
pub fn restack(root: &Path, stack: &str) -> Result<RestackReport, String> {
    let stack = stack.trim();
    let p = preset(stack).ok_or_else(|| format!("unknown stack {stack:?}"))?;
    let cfg = Config::load(root).unwrap_or_default();
    let from = if cfg.stack.is_empty() {
        "unknown".into()
    } else {
        cfg.stack.clone()
    };
    let name = if cfg.name.is_empty() {
        root.file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "project".into())
    } else {
        cfg.name.clone()
    };
    write_config(root, stack, &name)?;
    let cfg = Config::load(root).unwrap_or_default();
    std::fs::create_dir_all(root.join(&cfg.steps)).map_err(|e| e.to_string())?;
    if !root.join(&cfg.src).exists() {
        std::fs::create_dir_all(root.join(&cfg.src)).map_err(|e| e.to_string())?;
    }
    if stack == "rust" {
        write_rust_scaffold(root, &name, false)?;
    }
    if stack == "javascript" {
        write_js_scaffold(root, &name, false)?;
    }
    if stack == "python" {
        write_python_reporter(root)?;
        write_python_requirements(root, false)?;
        ignore_venv(root)?;
    }
    let removed = strip_foreign_artifacts(root, stack)?;
    let mut note = if from == stack {
        format!("Already {stack}.")
    } else {
        format!("Stack {from} → {stack}.")
    };
    if !removed.is_empty() {
        note.push_str(" Removed leftover ");
        note.push_str(&removed.join(", "));
        note.push('.');
    }
    if let Some(n) = stack_support_note(stack) {
        note.push(' ');
        note.push_str(n);
    }
    if stack == "rust" {
        note.push_str(" Play writes tests/shalt.rs.");
    }
    if stack == "javascript" {
        note.push_str(" Play writes steps/.");
    }
    Ok(RestackReport {
        from,
        to: stack.into(),
        removed,
        label: p.label.into(),
        note,
    })
}

fn strip_foreign_artifacts(root: &Path, keep: &str) -> Result<Vec<String>, String> {
    let mut removed = Vec::new();
    if keep != "python" {
        for rel in [
            "requirements.txt",
            "pytest.ini",
            "conftest.py",
            ".shalt/shalt_report.py",
        ] {
            remove_file(root.join(rel), rel, &mut removed)?;
        }
        if keep == "javascript" {
            remove_python_files_in(root.join("steps"), "steps", &mut removed)?;
        } else {
            remove_python_tree(root.join("steps"), "steps/", &mut removed)?;
        }
        reset_python_contract(root, keep, &mut removed)?;
        remove_python_files_in(root.join("src"), "src", &mut removed)?;
    }
    Ok(removed)
}

fn remove_file(path: PathBuf, rel: &str, removed: &mut Vec<String>) -> Result<(), String> {
    if path.is_file() {
        std::fs::remove_file(&path).map_err(|e| format!("{rel}: {e}"))?;
        removed.push(rel.into());
    }
    Ok(())
}

fn remove_python_tree(dir: PathBuf, rel: &str, removed: &mut Vec<String>) -> Result<(), String> {
    if !dir.is_dir() {
        return Ok(());
    }
    if dir_has_python(&dir) {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("{rel}: {e}"))?;
        removed.push(rel.into());
    }
    Ok(())
}

fn remove_python_files_in(dir: PathBuf, rel: &str, removed: &mut Vec<String>) -> Result<(), String> {
    if !dir.is_dir() {
        return Ok(());
    }
    let rd = match std::fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(_) => return Ok(()),
    };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name();
        let n = name.to_string_lossy();
        if p.is_file() && (n.ends_with(".py") || n == "conftest.py") {
            std::fs::remove_file(&p).map_err(|e| format!("{rel}/{n}: {e}"))?;
            removed.push(format!("{rel}/{n}"));
        }
    }
    Ok(())
}

fn dir_has_python(dir: &Path) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return false;
    };
    rd.flatten().any(|e| {
        let n = e.file_name();
        let n = n.to_string_lossy();
        n.ends_with(".py") || n == "__pycache__"
    })
}

fn reset_python_contract(root: &Path, keep: &str, removed: &mut Vec<String>) -> Result<(), String> {
    let p = root.join("contract/interface.md");
    if !p.exists() {
        return Ok(());
    }
    let body = std::fs::read_to_string(&p).unwrap_or_default();
    let pythonish = body.contains("```python")
        || body.contains("PYTHONPATH")
        || body.contains("from mrp")
        || body.contains("pytest")
        || body.contains("pytest_bdd");
    if pythonish {
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let stub = if keep == "javascript" {
            JS_CONTRACT_STUB
        } else {
            RUST_CONTRACT_STUB
        };
        std::fs::write(&p, stub).map_err(|e| e.to_string())?;
        removed.push("contract/interface.md".into());
    }
    Ok(())
}

fn write_python_reporter(root: &Path) -> Result<(), String> {
    std::fs::create_dir_all(root.join(".shalt")).map_err(|e| e.to_string())?;
    let dest = root.join(".shalt/shalt_report.py");
    if dest.exists() {
        return Ok(());
    }
    std::fs::write(dest, python_reporter_template()).map_err(|e| e.to_string())
}

/// Pytest plugin. Lives in `.shalt/`, not `steps/`, so agents do not treat it as tests.
pub fn python_reporter_template() -> &'static str {
    r#"# shalt pytest reporter — lives in .shalt/, not the stepwright's zone
import json, os, re, sys
from pathlib import Path

RID_RE = re.compile(r"^rid:(S-[0-9a-f]{8})$")
_STATE = {"node_to_rid": {}, "outcomes": {}, "report": None}

src = Path(__file__).resolve().parents[1] / "src"  # workspace root / src
if str(src) not in sys.path:
    sys.path.insert(0, str(src))

def pytest_configure(config):
    _STATE["report"] = os.environ.get("SHALT_REPORT")

try:
    import pytest_bdd  # noqa: F401
except ImportError:
    pytest_bdd = None

if pytest_bdd is not None:
    def pytest_bdd_before_scenario(request, feature, scenario):
        for tag in getattr(scenario, "tags", None) or []:
            name = str(tag).strip().lstrip("@")
            m = RID_RE.fullmatch(name)
            if m:
                _STATE["node_to_rid"][request.node.nodeid] = m.group(1)
                return

def pytest_runtest_logreport(report):
    if report.when != "call" and not (report.when == "setup" and report.failed):
        return
    rid = _STATE["node_to_rid"].get(report.nodeid)
    if not rid:
        return
    outcome = "passed" if report.passed else "failed"
    detail = str(report.longrepr) if report.failed else ""
    prev = _STATE["outcomes"].get(rid)
    if prev is None or (prev["outcome"] == "passed" and outcome == "failed"):
        _STATE["outcomes"][rid] = {"outcome": outcome, "detail": detail, "nodeid": report.nodeid}

def pytest_sessionfinish(session, exitstatus):
    path = _STATE["report"]
    if not path:
        return
    p = Path(path)
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(json.dumps({
        "results": _STATE["outcomes"],
        "exitstatus": int(exitstatus),
    }, indent=2), encoding="utf-8")
"#
}
