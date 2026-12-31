//! Scripted Hermes stand-in: the agent writes files; Shalt only gates.

use std::fs;
use std::process::Command;
use tempfile::TempDir;

fn shalt() -> Command {
    Command::new(env!("CARGO_BIN_EXE_shalt"))
}

fn run(home: &std::path::Path, root: &std::path::Path, args: &[&str]) -> std::process::Output {
    shalt()
        .env("SHALT_HOME", home)
        .args(args)
        .current_dir(root)
        .output()
        .unwrap()
}

fn text(out: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn npm_install(root: &std::path::Path) {
    let npm = Command::new("npm")
        .args(["install", "--no-fund", "--no-audit"])
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        npm.status.success(),
        "npm install cucumber failed:\n{}{}",
        String::from_utf8_lossy(&npm.stdout),
        String::from_utf8_lossy(&npm.stderr)
    );
}

const TS_IMPL: &str = "web/src/reassign/applyReassign.ts";
const TS_STEPS: &str = "web/src/reassign/applyReassign.test.ts";

fn ts_repo(root: &std::path::Path, existing_steps: bool) {
    fs::create_dir_all(root.join("web/src/reassign")).unwrap();
    fs::write(
        root.join("package.json"),
        r#"{"name":"rivlet-mrp","type":"module","dependencies":{"@cucumber/cucumber":"^11.0.0"}}"#,
    )
    .unwrap();
    fs::write(
        root.join(TS_IMPL),
        "export function applyReassign(kind: string): string { return 'idle'; }\n",
    )
    .unwrap();
    if existing_steps {
        fs::write(
            root.join(TS_STEPS),
            "import { When } from '@cucumber/cucumber';\nWhen('I reassign open work', function () {\n  return 'pending';\n});\n",
        )
        .unwrap();
    }
    fs::write(
        root.join("shalt.toml"),
        r#"[project]
name = "rivlet_mrp"
stack = "javascript"

[zones]
src = ["web/src"]
steps = ["web/src/reassign/applyReassign.test.ts"]

[zones.implementer]
write = ["web/src/reassign/applyReassign.ts"]
read = ["spec", "contract", "web/src/reassign/applyReassign.ts"]

[zones.stepwright]
write = ["web/src/reassign/applyReassign.test.ts", "contract"]
read = ["spec", "web/src/reassign/applyReassign.test.ts", "contract"]

[ui]
surface = "none"
"#,
    )
    .unwrap();
}

fn write_ts_spec(root: &std::path::Path) {
    fs::create_dir_all(root.join("spec")).unwrap();
    if let Ok(rd) = fs::read_dir(root.join("spec")) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.extension().and_then(|s| s.to_str()) == Some("feature") {
                let _ = fs::remove_file(p);
            }
        }
    }
    fs::write(
        root.join("spec/reassign.feature"),
        "@epic:reassign\nFeature: Reassign work\n  Scenario: Reassign open work\n    When I reassign open work\n    Then the work is reassigned\n    #observe: applyReassign open is reassigned\n  Scenario: Keep closed work\n    When I reassign closed work\n    Then the work stays closed\n    #observe: applyReassign closed stays closed\n  Scenario: Reject missing work\n    When I reassign missing work\n    Then the reassignment fails\n    #observe: applyReassign missing fails\n",
    )
    .unwrap();
}

fn write_ts_steps(root: &std::path::Path) {
    fs::write(
        root.join(TS_STEPS),
        "import assert from 'node:assert/strict';\nimport { When, Then } from '@cucumber/cucumber';\nimport { applyReassign } from './applyReassign.ts';\nWhen('I reassign open work', function () {\n  this.out = applyReassign('open');\n});\nThen('the work is reassigned', function () {\n  assert.equal(this.out, 'reassigned');\n});\nWhen('I reassign closed work', function () {\n  this.out = applyReassign('closed');\n});\nThen('the work stays closed', function () {\n  assert.equal(this.out, 'closed');\n});\nWhen('I reassign missing work', function () {\n  this.out = applyReassign('missing');\n});\nThen('the reassignment fails', function () {\n  assert.equal(this.out, 'failed');\n});\n",
    )
    .unwrap();
}

fn write_ts_impl(root: &std::path::Path) {
    fs::write(
        root.join(TS_IMPL),
        "export function applyReassign(kind: string): string {\n  if (kind === 'open') return 'reassigned';\n  if (kind === 'closed') return 'closed';\n  return 'failed';\n}\n",
    )
    .unwrap();
}

fn hermes_ts_slice(existing_steps: bool) {
    let t = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    ts_repo(t.path(), existing_steps);
    npm_install(t.path());
    let root = t.path().to_str().unwrap();

    let spec = run(
        home.path(),
        t.path(),
        &[
            "--root",
            root,
            "spec",
            "request",
            "Add reassignment of work items",
        ],
    );
    assert!(spec.status.success(), "{}", text(&spec));
    write_ts_spec(t.path());
    let valid = run(home.path(), t.path(), &["--root", root, "spec", "validate"]);
    assert!(valid.status.success(), "{}", text(&valid));
    let approve = run(
        home.path(),
        t.path(),
        &["--root", root, "approve", "--yes", "--by", "hermes"],
    );
    assert!(approve.status.success(), "{}", text(&approve));
    let start = run(home.path(), t.path(), &["--root", root, "start"]);
    assert!(start.status.success(), "{}", text(&start));

    write_ts_steps(t.path());
    let check_tests = run(home.path(), t.path(), &["--root", root, "check"]);
    assert!(check_tests.status.success(), "{}", text(&check_tests));
    assert!(
        t.path().join(TS_STEPS).is_file(),
        "test zone must stay a file"
    );
    assert!(!t.path().join(TS_STEPS).is_dir());

    write_ts_impl(t.path());
    let check_impl = run(home.path(), t.path(), &["--root", root, "check"]);
    assert!(check_impl.status.success(), "{}", text(&check_impl));

    let verify = run(
        home.path(),
        t.path(),
        &["--root", root, "--format", "json", "verify"],
    );
    let verify_text = text(&verify);
    assert!(verify.status.success(), "{verify_text}");
    assert!(verify_text.contains("\"ok\":true"), "{verify_text}");
    let after = fs::read_to_string(t.path().join(TS_IMPL)).unwrap();
    assert!(after.contains("reassigned"), "{after}");
}

#[test]
fn hermes_js_existing_test_ts_file_zone() {
    hermes_ts_slice(true);
}

#[test]
fn hermes_js_new_test_ts_file_zone() {
    hermes_ts_slice(false);
}

#[test]
fn hermes_zone_violation_fails_check() {
    let t = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    ts_repo(t.path(), true);
    let root = t.path().to_str().unwrap();
    write_ts_spec(t.path());
    let start = run(home.path(), t.path(), &["--root", root, "start"]);
    assert!(start.status.success(), "{}", text(&start));
    fs::write(t.path().join("README.md"), "out of zone\n").unwrap();
    let check = run(home.path(), t.path(), &["--root", root, "check"]);
    let check_text = text(&check);
    assert!(!check.status.success(), "{check_text}");
    assert!(check_text.contains("README.md"), "{check_text}");
    assert!(check_text.contains("\"ok\":false"), "{check_text}");
}

const RUST_IMPL: &str = "crates/split/src/lib.rs";
const RUST_STEPS: &str = "crates/split/tests/counter_pay.rs";

fn rust_repo(root: &std::path::Path) {
    fs::create_dir_all(root.join("crates/split/src")).unwrap();
    fs::create_dir_all(root.join("crates/split/tests")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/split\"]\nresolver = \"2\"\n",
    )
    .unwrap();
    fs::write(
        root.join("crates/split/Cargo.toml"),
        "[package]\nname = \"split\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dev-dependencies]\ncucumber = { version = \"0.23\", features = [\"output-json\"] }\nfutures = \"0.3\"\n\n[[test]]\nname = \"counter_pay\"\nharness = false\n",
    )
    .unwrap();
    fs::write(root.join(RUST_IMPL), "pub fn counter_pay(n: i32) -> i32 { n + 2 }\n").unwrap();
    fs::write(root.join(RUST_STEPS), "fn main() {}\n").unwrap();
    fs::write(
        root.join("shalt.toml"),
        r#"[project]
name = "split"
stack = "rust"

[zones]
src = ["crates/split/src"]
steps = ["crates/split/tests/counter_pay.rs"]

[zones.implementer]
write = ["crates/split/src/lib.rs"]
read = ["spec", "contract", "crates/split/src/lib.rs"]

[zones.stepwright]
write = ["crates/split/tests/counter_pay.rs", "contract"]
read = ["spec", "crates/split/tests/counter_pay.rs", "contract"]

[runner]
command = "cargo test --test shalt"
format = "cucumber-json"
report = ".shalt/cucumber.json"

[runner.env]
SHALT_REPORT = "{report}"

[ui]
surface = "none"
"#,
    )
    .unwrap();
}

#[test]
fn hermes_rust_custom_test_file_zone() {
    let t = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    rust_repo(t.path());
    let root = t.path().to_str().unwrap();
    fs::create_dir_all(t.path().join("spec")).unwrap();
    fs::write(
        t.path().join("spec/counter.feature"),
        "@epic:counter\nFeature: Counter pay\n  Scenario: Pay once\n    Given a counter at 1\n    When I pay the counter\n    Then the paid counter is 2\n    #observe: counter_pay 1 is 2\n  Scenario: Pay twice\n    Given a counter at 1\n    When I pay twice\n    Then the doubled counter is 3\n    #observe: counter_pay twice from 1 is 3\n  Scenario: Pay zero\n    Given a counter at 0\n    When I pay zero\n    Then the paid counter stays zero\n    #observe: counter_pay 0 stays 0\n",
    )
    .unwrap();
    let valid = run(home.path(), t.path(), &["--root", root, "spec", "validate"]);
    assert!(valid.status.success(), "{}", text(&valid));
    let approve = run(
        home.path(),
        t.path(),
        &["--root", root, "approve", "--yes", "--by", "hermes"],
    );
    assert!(approve.status.success(), "{}", text(&approve));
    let start = run(home.path(), t.path(), &["--root", root, "start"]);
    assert!(start.status.success(), "{}", text(&start));

    fs::write(
        t.path().join(RUST_STEPS),
        r#"use cucumber::{given, then, when, World};

#[derive(Debug, Default, World)]
pub struct W {
    n: i32,
    out: i32,
}

#[given(expr = "a counter at {int}")]
fn given_counter(w: &mut W, n: i32) {
    w.n = n;
}

#[when("I pay the counter")]
fn when_pay(w: &mut W) {
    w.out = split::counter_pay(w.n);
}

#[then(expr = "the paid counter is {int}")]
fn then_paid(w: &mut W, expected: i32) {
    assert_eq!(w.out, expected);
}

#[when("I pay twice")]
fn when_twice(w: &mut W) {
    w.out = split::counter_pay(split::counter_pay(w.n));
}

#[then(expr = "the doubled counter is {int}")]
fn then_doubled(w: &mut W, expected: i32) {
    assert_eq!(w.out, expected);
}

#[when("I pay zero")]
fn when_zero(w: &mut W) {
    w.n = 0;
    w.out = split::counter_pay(w.n);
}

#[then("the paid counter stays zero")]
fn then_zero(w: &mut W) {
    assert_eq!(w.out, 0);
}

fn main() {
    let path = std::env::var("SHALT_REPORT").unwrap_or_else(|_| ".shalt/cucumber.json".into());
    if let Some(dir) = std::path::Path::new(&path).parent() {
        std::fs::create_dir_all(dir).ok();
    }
    let spec = std::env::var("SHALT_SPEC").unwrap_or_else(|_| "spec".into());
    let file = std::fs::File::create(&path).expect("report");
    futures::executor::block_on(
        W::cucumber()
            .with_writer(cucumber::writer::Json::new(file))
            .run(spec),
    );
}
"#,
    )
    .unwrap();
    let check_tests = run(home.path(), t.path(), &["--root", root, "check"]);
    assert!(check_tests.status.success(), "{}", text(&check_tests));
    assert!(
        !t.path().join("tests/shalt.rs").exists(),
        "must not invent tests/shalt.rs"
    );

    fs::write(
        t.path().join(RUST_IMPL),
        "pub fn counter_pay(n: i32) -> i32 {\n    if n == 0 { 0 } else { n + 1 }\n}\n",
    )
    .unwrap();
    let check_impl = run(home.path(), t.path(), &["--root", root, "check"]);
    assert!(check_impl.status.success(), "{}", text(&check_impl));

    let verify = run(
        home.path(),
        t.path(),
        &["--root", root, "--format", "json", "verify"],
    );
    let verify_text = text(&verify);
    assert!(verify.status.success(), "{verify_text}");
    assert!(verify_text.contains("\"ok\":true"), "{verify_text}");
}
