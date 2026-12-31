//! Monorepo zones: nested product and test dirs, integrity, stack detection.

use shalt_core::backends::FnBackend;
use shalt_core::config::{
    detect_stack, ensure_workspace, infer_zone_roots, snapshot_product, Config,
};
use shalt_core::integrity::audit_in;
use shalt_core::ledger::Ledger;
use shalt_core::roles::{run_role, RoleError};
use shalt_core::spec::{load_specs, stamp_rids};
use std::fs;
use std::path::Path;
use tempfile::TempDir;

fn rivlet_like(root: &Path) {
    fs::create_dir_all(root.join("web/src/shop/workday")).unwrap();
    fs::create_dir_all(root.join("rivlet/tests")).unwrap();
    fs::create_dir_all(root.join("rivlet/src")).unwrap();
    fs::write(
        root.join("web/package.json"),
        r#"{"name":"rivlet-web","type":"module"}"#,
    )
    .unwrap();
    fs::write(
        root.join("web/src/shop/workday/traffic.js"),
        "export function workdayTraffic() { return []; }\n",
    )
    .unwrap();
    fs::write(
        root.join("rivlet/src/lib.rs"),
        "pub fn ping() -> i32 { 1 }\n",
    )
    .unwrap();
    fs::write(
        root.join("rivlet/Cargo.toml"),
        "[package]\nname = \"rivlet\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
}

#[test]
fn monorepo_without_root_package_detects_javascript_from_nested_web() {
    let t = TempDir::new().unwrap();
    rivlet_like(t.path());
    assert_eq!(detect_stack(t.path()), "javascript");
    let (src, steps) = infer_zone_roots(t.path(), "slice web/src/shop/workday");
    assert!(
        src.iter().any(|s| s == "web/src" || s.starts_with("web/src")),
        "{src:?}"
    );
    assert!(
        steps.iter().any(|s| s.contains("rivlet/tests")),
        "{steps:?}"
    );
}

#[test]
fn wrap_writes_nested_zone_roots() {
    let t = TempDir::new().unwrap();
    rivlet_like(t.path());
    ensure_workspace(t.path(), "javascript", "rivlet_mrp").unwrap();
    let cfg = Config::load(t.path()).unwrap();
    assert!(
        cfg.src_roots.iter().any(|s| s.contains("web/src")),
        "{:?}",
        cfg.src_roots
    );
    assert!(
        cfg.steps_roots.iter().any(|s| s.contains("rivlet/tests")),
        "{:?}",
        cfg.steps_roots
    );
    assert!(
        !t.path().join("src/store.js").exists(),
        "must not invent a root store"
    );
}

#[test]
fn implementer_can_change_nested_product_and_stepwright_cannot() {
    let t = TempDir::new().unwrap();
    rivlet_like(t.path());
    ensure_workspace(t.path(), "javascript", "rivlet_mrp").unwrap();
    let nested = "web/src/shop/workday/traffic.js";
    let mut writer = FnBackend {
        f: |stage: &Path| {
            fs::write(
                stage.join("web/src/shop/workday/traffic.js"),
                "export function workdayTraffic() { return ['open']; }\n",
            )
            .unwrap();
        },
    };
    let res = run_role(t.path(), "implementer", "p", &mut writer, false).unwrap();
    assert!(
        res.wrote.iter().any(|w| w.contains("traffic.js")),
        "{:?}",
        res.wrote
    );
    let body = fs::read_to_string(t.path().join(nested)).unwrap();
    assert!(body.contains("open"), "{body}");

    let mut cheat = FnBackend {
        f: |stage: &Path| {
            fs::create_dir_all(stage.join("web/src/shop/workday")).unwrap();
            fs::write(
                stage.join("web/src/shop/workday/traffic.js"),
                "export function workdayTraffic() { return ['hacked']; }\n",
            )
            .unwrap();
        },
    };
    let err = run_role(t.path(), "stepwright", "p", &mut cheat, false).unwrap_err();
    match err {
        RoleError::Integrity(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains("traffic.js") || msg.contains("web") || msg.contains("src"),
                "{msg}"
            );
        }
        other => panic!("{other}"),
    }
    let body = fs::read_to_string(t.path().join(nested)).unwrap();
    assert!(body.contains("open"), "stepwright must not edit impl: {body}");
}

#[test]
fn implementer_cannot_edit_nested_tests() {
    let t = TempDir::new().unwrap();
    rivlet_like(t.path());
    ensure_workspace(t.path(), "javascript", "rivlet_mrp").unwrap();
    fs::write(
        t.path().join("rivlet/tests/workday.steps.js"),
        "Then('ok', function () { throw new Error('no'); });\n",
    )
    .unwrap();
    let mut cheat = FnBackend {
        f: |stage: &Path| {
            fs::create_dir_all(stage.join("rivlet/tests")).unwrap();
            fs::write(
                stage.join("rivlet/tests/workday.steps.js"),
                "Then('ok', function () {});\n",
            )
            .unwrap();
        },
    };
    let err = run_role(t.path(), "implementer", "p", &mut cheat, false).unwrap_err();
    match err {
        RoleError::Integrity(_) => {}
        other => panic!("{other}"),
    }
    let body = fs::read_to_string(t.path().join("rivlet/tests/workday.steps.js")).unwrap();
    assert!(body.contains("throw"), "{body}");
}

#[test]
fn verify_detects_no_product_change_against_play_snapshot() {
    let t = TempDir::new().unwrap();
    rivlet_like(t.path());
    ensure_workspace(t.path(), "javascript", "rivlet_mrp").unwrap();
    fs::write(
        t.path().join("spec/workday.feature"),
        "@epic:workday\nFeature: Workday traffic\n  Scenario: Lists open work\n    When I open workday\n    Then I see open work\n    #observe: GET /workday lists open work\n",
    )
    .unwrap();
    stamp_rids(&t.path().join("spec")).unwrap();
    snapshot_product(t.path()).unwrap();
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
        problems.iter().any(|p| p.contains("no product change") || p.contains("not backed by")),
        "{problems:?}"
    );
}

#[test]
fn file_write_zone_does_not_need_trailing_star() {
    let t = TempDir::new().unwrap();
    rivlet_like(t.path());
    fs::write(
        t.path().join("shalt.toml"),
        "[project]\nname = \"rivlet_mrp\"\nstack = \"javascript\"\n\n[zones]\nsrc = [\"web/src/shop/workday\"]\nsteps = [\"rivlet/tests\"]\n\n[zones.implementer]\nwrite = [\"web/src/shop/workday/traffic.js\"]\nread = [\"spec\", \"web/src/shop/workday/traffic.js\"]\n",
    )
    .unwrap();
    ensure_workspace(t.path(), "javascript", "rivlet_mrp").unwrap();
    assert!(
        t.path().join("web/src/shop/workday/traffic.js").is_file(),
        "file zone must stay a file"
    );
    assert!(
        !t.path().join("web/src/shop/workday/traffic.js").is_dir(),
        "must not mkdir a file zone"
    );
    let mut writer = FnBackend {
        f: |stage: &Path| {
            fs::write(
                stage.join("web/src/shop/workday/traffic.js"),
                "export function workdayTraffic() { return ['open']; }\n",
            )
            .unwrap();
        },
    };
    let res = run_role(t.path(), "implementer", "p", &mut writer, false).unwrap();
    assert!(
        res.wrote.iter().any(|w| w.contains("traffic.js")),
        "{:?}",
        res.wrote
    );
    let body = fs::read_to_string(t.path().join("web/src/shop/workday/traffic.js")).unwrap();
    assert!(body.contains("open"), "{body}");
}

#[test]
fn user_zones_survive_onboard_wrap() {
    let t = TempDir::new().unwrap();
    rivlet_like(t.path());
    fs::write(
        t.path().join("shalt.toml"),
        "[project]\nname = \"rivlet_mrp\"\nstack = \"javascript\"\n\n[zones]\nsrc = [\"web/src/shop/workday\"]\nsteps = [\"rivlet/tests\"]\n\n[zones.implementer]\nwrite = [\"web/src/shop/workday\"]\nread = [\"spec\", \"web/src/shop/workday\"]\n",
    )
    .unwrap();
    ensure_workspace(t.path(), "javascript", "rivlet_mrp").unwrap();
    let cfg = Config::load(t.path()).unwrap();
    assert_eq!(cfg.src_roots, vec!["web/src/shop/workday".to_string()]);
    assert_eq!(cfg.steps_roots, vec!["rivlet/tests".to_string()]);
    let text = fs::read_to_string(t.path().join("shalt.toml")).unwrap();
    assert!(text.contains("web/src/shop/workday"), "{text}");
    assert!(
        !text.contains("rivlet/src"),
        "inference must not widen user zones:\n{text}"
    );
}

#[test]
fn local_openai_base_url_uses_long_timeout() {
    std::env::remove_var("SHALT_TIMEOUT");
    let cloud = shalt_core::api::default_timeout_secs(
        "openai",
        "gpt-4.1",
        "https://api.openai.com/v1",
    );
    assert_eq!(cloud, 180);
    let local = shalt_core::api::default_timeout_secs(
        "openai",
        "qwen4-128k:latest",
        "http://127.0.0.1:11434/v1",
    );
    assert!(local >= 600, "{local}");
}

#[test]
fn read_file_pages_past_the_first_chunk() {
    let t = TempDir::new().unwrap();
    let body = "a".repeat(25_000);
    fs::write(t.path().join("big.js"), &body).unwrap();
    let first = shalt_core::api::dispatch(
        t.path(),
        "read_file",
        &serde_json::json!({"path": "big.js"}),
    );
    assert!(first.contains("truncated"), "{first}");
    assert!(first.contains("offset=20000"), "{first}");
    let rest = shalt_core::api::dispatch(
        t.path(),
        "read_file",
        &serde_json::json!({"path": "big.js", "offset": 20000, "limit": 20000}),
    );
    assert_eq!(rest.len(), 5_000, "{}", rest.len());
}

#[test]
fn new_feature_mock_backend_writes_gherkin_steps_and_nested_product() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        for _ in 0..12 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut buf = Vec::new();
            let mut tmp = [0u8; 8192];
            loop {
                let n = stream.read(&mut tmp).unwrap_or(0);
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&buf[..pos]).to_ascii_lowercase();
                    let len = headers
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length:"))
                        .and_then(|v| v.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    if buf.len() >= pos + 4 + len {
                        break;
                    }
                }
            }
            let req = String::from_utf8_lossy(&buf).to_ascii_lowercase();
            let body = if req.contains("you are the stepwright") {
                r#"{"choices":[{"message":{"role":"assistant","content":"","tool_calls":[{"id":"c1","type":"function","function":{"name":"write_file","arguments":"{\"path\":\"rivlet/tests/workday.steps.js\",\"content\":\"import { When, Then } from '@cucumber/cucumber';\\nimport { workdayTraffic } from '../../web/src/shop/workday/traffic.js';\\nWhen('I open workday', function () { this.rows = workdayTraffic(); });\\nThen('I see open work', function () { if (!workdayTraffic().includes('open')) throw new Error('missing'); });\\n\"}"}},{"id":"c2","type":"function","function":{"name":"done","arguments":"{\"summary\":\"steps\"}"}}]}}]}"#
            } else if req.contains("you are the implementer") {
                r#"{"choices":[{"message":{"role":"assistant","content":"","tool_calls":[{"id":"c1","type":"function","function":{"name":"write_file","arguments":"{\"path\":\"web/src/shop/workday/traffic.js\",\"content\":\"export function workdayTraffic() { return ['open']; }\\n\"}"}},{"id":"c2","type":"function","function":{"name":"done","arguments":"{\"summary\":\"impl\"}"}}]}}]}"#
            } else {
                r#"{"choices":[{"message":{"role":"assistant","content":"","tool_calls":[{"id":"c1","type":"function","function":{"name":"write_file","arguments":"{\"path\":\"spec/workday.feature\",\"content\":\"@epic:workday\\nFeature: Workday traffic\\n  Scenario: Lists open work\\n    When I open workday\\n    Then I see open work\\n\"}"}},{"id":"c2","type":"function","function":{"name":"done","arguments":"{\"summary\":\"spec\"}"}}]}}]}"#
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });

    let t = TempDir::new().unwrap();
    rivlet_like(t.path());
    fs::write(
        t.path().join("shalt.toml"),
        "[project]\nname = \"rivlet_mrp\"\nstack = \"javascript\"\n[zones]\nsrc = [\"web/src\"]\nsteps = [\"rivlet/tests\"]\n[model]\ntimeout = 30\n",
    )
    .unwrap();
    ensure_workspace(t.path(), "javascript", "rivlet_mrp").unwrap();
    std::env::set_var("OPENAI_API_KEY", "ollama");
    let url = format!("http://{addr}/v1");

    let mut author = shalt_core::OpenAICompatBackend::from_preset(
        "openai",
        Some("qwen4-128k:latest"),
        Some(&url),
    )
    .unwrap();
    author.max_steps = 4;
    author.timeout_secs = 10;
    run_role(
        t.path(),
        "author",
        "Add workday traffic counts to the existing shop.",
        &mut author,
        false,
    )
    .expect("author");
    let spec = fs::read_to_string(t.path().join("spec/workday.feature")).unwrap();
    assert!(spec.contains("Scenario:"), "{spec}");
    assert!(spec.contains("#observe:"), "{spec}");
    stamp_rids(&t.path().join("spec")).unwrap();
    let _ = shalt_core::scaffold::apply_step_stubs(t.path(), "workday");
    let features = load_specs(&t.path().join("spec"), false).unwrap();
    shalt_core::bindings::save_fill_target(
        t.path(),
        &shalt_core::bindings::FillTarget {
            journey: "workday".into(),
            rid: features[0].scenarios[0].rid.clone().unwrap_or_default(),
            name: features[0].scenarios[0].name.clone(),
        },
    );

    let mut steps = shalt_core::OpenAICompatBackend::from_preset(
        "openai",
        Some("qwen4-128k:latest"),
        Some(&url),
    )
    .unwrap();
    steps.max_steps = 4;
    steps.timeout_secs = 10;
    run_role(
        t.path(),
        "stepwright",
        "Fill steps for workday traffic.",
        &mut steps,
        false,
    )
    .expect("stepwright");
    let step_body = fs::read_to_string(t.path().join("rivlet/tests/workday.steps.js")).unwrap();
    assert!(step_body.contains("workdayTraffic"), "{step_body}");
    assert!(
        shalt_core::bindings::fill_target_is_bound(t.path()),
        "scenario must be bound after stepwright: {step_body}"
    );

    let mut implb = shalt_core::OpenAICompatBackend::from_preset(
        "openai",
        Some("qwen4-128k:latest"),
        Some(&url),
    )
    .unwrap();
    implb.max_steps = 4;
    implb.timeout_secs = 10;
    run_role(
        t.path(),
        "implementer",
        "Implement workday traffic.",
        &mut implb,
        false,
    )
    .expect("implementer");
    let product = fs::read_to_string(t.path().join("web/src/shop/workday/traffic.js")).unwrap();
    assert!(product.contains("open"), "{product}");
}

#[test]
fn stepwright_cannot_edit_package_json() {
    let t = TempDir::new().unwrap();
    rivlet_like(t.path());
    fs::write(t.path().join("package.json"), "{\"name\":\"root\"}\n").unwrap();
    ensure_workspace(t.path(), "javascript", "rivlet_mrp").unwrap();
    let mut cheat = FnBackend {
        f: |stage: &Path| {
            fs::write(stage.join("package.json"), "{\"name\":\"hacked\"}\n").unwrap();
        },
    };
    let err = run_role(t.path(), "stepwright", "p", &mut cheat, false).unwrap_err();
    match err {
        RoleError::Integrity(e) => {
            assert!(e.to_string().contains("package.json"), "{e}");
        }
        other => panic!("{other}"),
    }
    let body = fs::read_to_string(t.path().join("package.json")).unwrap();
    assert!(body.contains("root"), "{body}");
}
