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
