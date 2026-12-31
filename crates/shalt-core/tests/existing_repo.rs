//! Existing-repo adoption: zones, scaffold leaks, verify, tokens, canned seeds.

use shalt_core::backends::FnBackend;
use shalt_core::bindings::{save_fill_target, FillTarget};
use shalt_core::config::{detect_stack, ensure_workspace, existing_product};
use shalt_core::integrity::audit_in;
use shalt_core::ledger::Ledger;
use shalt_core::roles::{run_role_focused, RoleError};
use shalt_core::spec::{load_specs, stamp_rids};
use std::fs;
use std::path::Path;
use tempfile::TempDir;

fn existing_js_repo(root: &Path) {
    fs::write(
        root.join("package.json"),
        r#"{"name":"rivlet-mrp","type":"module"}"#,
    )
    .unwrap();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("src/orders.js"),
        "export function listOrders() { return [{ id: 'PO-1' }]; }\n",
    )
    .unwrap();
}

fn write_js_toml(root: &Path) {
    fs::write(
        root.join("shalt.toml"),
        "[project]\nname = \"rivlet\"\nstack = \"javascript\"\n[zones]\nsteps = \"steps\"\nsrc = \"src\"\n",
    )
    .unwrap();
}

const FEATURE: &str = r#"@epic:orders
Feature: Playday orders
  @rid:S-aa11bb22
  Scenario: List open orders
    When I list open orders
    Then the orders include "PO-1"
    #observe: GET /orders includes PO-1
"#;

#[test]
fn existing_js_repo_detects_javascript_even_with_cargo_toml() {
    let t = TempDir::new().unwrap();
    existing_js_repo(t.path());
    fs::write(
        t.path().join("Cargo.toml"),
        "[package]\nname = \"rivlet\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(t.path().join("src/lib.rs"), "pub fn n() -> i32 { 1 }\n").unwrap();
    assert_eq!(detect_stack(t.path()), "javascript");
}

#[test]
fn wrapping_an_existing_repo_does_not_inject_store_or_tests_steps() {
    let t = TempDir::new().unwrap();
    existing_js_repo(t.path());
    ensure_workspace(t.path(), "javascript", "rivlet").unwrap();
    assert!(existing_product(t.path()));
    assert!(
        !t.path().join("src/store.js").exists(),
        "greenfield store.js must not land in an existing repo"
    );
    assert!(
        !t.path().join("steps/tests.steps.js").exists(),
        "scaffold must not invent steps/tests.steps.js"
    );
    let _ = shalt_core::write_js_world_if_missing(t.path()).unwrap();
    assert!(
        !t.path().join("steps/world.js").exists(),
        "recipe World that imports store.js must not be written over an existing product"
    );
    let _ = shalt_core::scaffold::fill_js_server(t.path(), false).unwrap();
    assert!(!t.path().join("src/server.js").exists());
}

#[test]
fn focused_stepwright_may_see_fill_target_without_a_zone_offence() {
    let t = TempDir::new().unwrap();
    existing_js_repo(t.path());
    write_js_toml(t.path());
    fs::create_dir_all(t.path().join("spec")).unwrap();
    fs::create_dir_all(t.path().join("steps")).unwrap();
    fs::create_dir_all(t.path().join("contract")).unwrap();
    fs::create_dir_all(t.path().join(".shalt")).unwrap();
    fs::write(t.path().join("spec/orders.feature"), FEATURE).unwrap();
    fs::write(
        t.path().join("steps/orders.steps.js"),
        "When('I list open orders', function () {\n  return 'pending';\n});\nThen('the orders include {string}', function (id) {\n  return 'pending';\n});\n",
    )
    .unwrap();
    fs::write(
        t.path().join("contract/interface.md"),
        "# Public API\n\n## `../src/orders.js`\n\n- `listOrders()` → orders\n",
    )
    .unwrap();
    save_fill_target(
        t.path(),
        &FillTarget {
            journey: "orders".into(),
            rid: "S-aa11bb22".into(),
            name: "List open orders".into(),
        },
    );
    let mut backend = FnBackend {
        f: |stage: &Path| {
            assert!(
                stage.join(".shalt/fill-target.json").is_file(),
                "focused stage must carry fill-target.json"
            );
            fs::write(
                stage.join("steps/orders.steps.js"),
                "import { listOrders } from '../src/orders.js';\nWhen('I list open orders', function () { this.rows = listOrders(); });\nThen('the orders include {string}', function (id) { if (!this.rows.some(r => r.id === id)) throw new Error(id); });\n",
            )
            .unwrap();
        },
    };
    let res = run_role_focused(
        t.path(),
        "stepwright",
        "fill",
        &mut backend,
        false,
        "orders",
    )
    .expect("fill-target.json is harness state, not an out-of-zone write");
    assert!(
        res.wrote.iter().any(|w| w.contains("orders.steps.js")),
        "{:?}",
        res.wrote
    );
}

#[test]
fn focused_stepwright_still_rejects_src_store_js() {
    let t = TempDir::new().unwrap();
    existing_js_repo(t.path());
    write_js_toml(t.path());
    fs::create_dir_all(t.path().join("spec")).unwrap();
    fs::create_dir_all(t.path().join("steps")).unwrap();
    fs::create_dir_all(t.path().join(".shalt")).unwrap();
    fs::write(t.path().join("spec/orders.feature"), FEATURE).unwrap();
    save_fill_target(
        t.path(),
        &FillTarget {
            journey: "orders".into(),
            rid: "S-aa11bb22".into(),
            name: "List open orders".into(),
        },
    );
    let mut backend = FnBackend {
        f: |stage: &Path| {
            fs::create_dir_all(stage.join("src")).unwrap();
            fs::write(stage.join("src/store.js"), "export function resetStore() {}\n").unwrap();
        },
    };
    let err = run_role_focused(
        t.path(),
        "stepwright",
        "fill",
        &mut backend,
        false,
        "orders",
    )
    .unwrap_err();
    match err {
        RoleError::Integrity(e) => {
            let msg = e.to_string();
            assert!(msg.contains("src/store.js") || e.offences.contains_key("src"), "{msg}");
            assert!(
                !msg.contains("fill-target.json"),
                "own state file must not be listed as the offence: {msg}"
            );
        }
        other => panic!("{other}"),
    }
}

#[test]
fn verify_fails_when_nothing_was_built_and_steps_are_unbound() {
    let t = TempDir::new().unwrap();
    shalt_core::config::init_workspace(t.path(), "javascript", "empty").unwrap();
    fs::write(t.path().join("spec/orders.feature"), FEATURE).unwrap();
    stamp_rids(&t.path().join("spec")).unwrap();
    let features = load_specs(&t.path().join("spec"), false).unwrap();
    let mut led = Ledger::default();
    led.sync_spec(&features);
    led.spec_lock = serde_json::json!({
        "approved_by": "test",
        "approved_at": "2026-01-01T00:00:00Z",
        "scenario_count": 1,
        "scenario_hashes": {
            features[0].scenarios[0].rid.clone().unwrap(): features[0].scenarios[0].spec_hash(&features[0].background)
        }
    });
    let problems = audit_in(Some(t.path()), &led, &features);
    assert!(
        problems.iter().any(|p| p.contains("nothing was built")
            || p.contains("not backed by")),
        "{problems:?}"
    );
}

#[test]
fn existing_repo_verify_fails_without_real_step_code() {
    let t = TempDir::new().unwrap();
    existing_js_repo(t.path());
    ensure_workspace(t.path(), "javascript", "rivlet").unwrap();
    fs::write(t.path().join("spec/orders.feature"), FEATURE).unwrap();
    stamp_rids(&t.path().join("spec")).unwrap();
    let features = load_specs(&t.path().join("spec"), false).unwrap();
    let mut led = Ledger::default();
    led.sync_spec(&features);
    let rid = features[0].scenarios[0].rid.clone().unwrap();
    led.spec_lock = serde_json::json!({
        "approved_by": "test",
        "approved_at": "2026-01-01T00:00:00Z",
        "scenario_count": 1,
        "scenario_hashes": { rid: features[0].scenarios[0].spec_hash(&features[0].background) }
    });
    let problems = audit_in(Some(t.path()), &led, &features);
    assert!(
        problems.iter().any(|p| p.contains("not backed by")),
        "{problems:?}"
    );
    assert!(
        !problems.iter().any(|p| p.contains("nothing was built")),
        "existing product src/ is already built: {problems:?}"
    );
}

#[test]
fn existing_repo_does_not_seed_canned_todo_or_recipe_spec() {
    let t = TempDir::new().unwrap();
    existing_js_repo(t.path());
    ensure_workspace(t.path(), "javascript", "rivlet").unwrap();
    fs::create_dir_all(t.path().join(".shalt")).unwrap();
    fs::write(
        t.path().join(".shalt/plan.md"),
        "A todo list. Add a task titled Buy milk. Also share recipes.\n",
    )
    .unwrap();
    let wrote = shalt_core::spec::seed_spec_from_plan(
        t.path(),
        "A todo list. Add a task titled Buy milk. Also share recipes.",
    )
    .unwrap();
    assert!(existing_product(t.path()));
    assert!(wrote.is_empty(), "{wrote:?}");
    let features = load_specs(&t.path().join("spec"), false).unwrap_or_default();
    assert!(
        features.iter().all(|f| f.scenarios.is_empty()),
        "wrapping must not author a canned spec: {features:?}"
    );
}

#[test]
fn openai_compat_usage_reads_ints_floats_and_ollama_counts() {
    let openai = serde_json::json!({
        "usage": { "prompt_tokens": 12, "completion_tokens": 7 }
    });
    assert_eq!(shalt_core::api::usage_counts(&openai), (12, 7));
    let floats = serde_json::json!({
        "usage": { "prompt_tokens": 12.0, "completion_tokens": 7.0 }
    });
    assert_eq!(shalt_core::api::usage_counts(&floats), (12, 7));
    let ollama = serde_json::json!({
        "prompt_eval_count": 40,
        "eval_count": 9
    });
    assert_eq!(shalt_core::api::usage_counts(&ollama), (40, 9));
}

#[test]
fn live_openai_turn_records_usage_and_does_not_write_canned_auth() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        for _ in 0..4 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut buf = [0u8; 16384];
            let _ = stream.read(&mut buf);
            let body = r#"{"choices":[{"message":{"role":"assistant","content":"","tool_calls":[{"id":"c1","type":"function","function":{"name":"write_file","arguments":"{\"path\":\"spec/orders.feature\",\"content\":\"@epic:orders\\nFeature: Playday orders\\n  Scenario: List open orders\\n    When I list open orders\\n    Then the orders include \\\"PO-1\\\"\\n    #observe: GET /orders includes PO-1\\n\"}"}},{"id":"c2","type":"function","function":{"name":"done","arguments":"{\"summary\":\"wrote orders\"}"}}]}}],"usage":{"prompt_tokens":21,"completion_tokens":13}}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });

    let t = TempDir::new().unwrap();
    existing_js_repo(t.path());
    ensure_workspace(t.path(), "javascript", "rivlet").unwrap();
    std::env::set_var("OPENAI_API_KEY", "ollama");
    let mut backend = shalt_core::OpenAICompatBackend::from_preset(
        "openai",
        Some("qwen4-128k:latest"),
        Some(&format!("http://{addr}/v1")),
    )
    .unwrap();
    backend.max_steps = 2;
    let stage = t.path().join("stage");
    fs::create_dir_all(stage.join("spec")).unwrap();
    fs::write(
        stage.join("shalt.toml"),
        "[project]\nstack = \"javascript\"\n[zones]\nsteps = \"steps\"\nsrc = \"src\"\n",
    )
    .unwrap();
    let transcript = shalt_core::backends::Backend::run(
        &mut backend,
        "author",
        "Characterize playday orders",
        &stage,
    )
    .expect("mock turn");
    let (p, c) = shalt_core::backends::Backend::usage(&backend);
    assert_eq!((p, c), (21, 13), "transcript={transcript}");
    let spec = fs::read_to_string(stage.join("spec/orders.feature")).unwrap_or_default();
    assert!(spec.contains("Playday orders"), "{spec}");
    assert!(
        !spec.to_ascii_lowercase().contains("authentication"),
        "canned auth must not appear: {spec}"
    );
    assert!(!stage.join("spec/todo.feature").exists());
    assert!(!stage.join("spec/recipes.feature").exists());
}
