//! CLI exit codes: verify and play fail when the product did not change.

use std::fs;
use std::process::Command;
use tempfile::TempDir;

fn shalt() -> Command {
    Command::new(env!("CARGO_BIN_EXE_shalt"))
}

fn existing_js(root: &std::path::Path) {
    fs::write(
        root.join("package.json"),
        r#"{"name":"rivlet-mrp","type":"module"}"#,
    )
    .unwrap();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("src/orders.js"),
        "export function listOrders() { return []; }\n",
    )
    .unwrap();
}

const FEATURE: &str = r#"@epic:orders
Feature: Playday orders
  Scenario: List open orders
    When I list open orders
    Then the orders include "PO-1"
    #observe: GET /orders includes PO-1
"#;

#[test]
fn verify_fails_on_empty_diff_after_approve() {
    let t = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    existing_js(t.path());
    fs::create_dir_all(t.path().join("spec")).unwrap();
    fs::write(t.path().join("spec/orders.feature"), FEATURE).unwrap();
    let init = shalt()
        .env("SHALT_HOME", home.path())
        .args(["--root", t.path().to_str().unwrap(), "init", "--stack", "javascript"])
        .output()
        .unwrap();
    assert!(init.status.success(), "{}", String::from_utf8_lossy(&init.stderr));
    let approve = shalt()
        .env("SHALT_HOME", home.path())
        .args([
            "--root",
            t.path().to_str().unwrap(),
            "approve",
            "--yes",
            "--by",
            "test",
        ])
        .output()
        .unwrap();
    assert!(
        approve.status.success(),
        "{}",
        String::from_utf8_lossy(&approve.stderr)
    );
    let verify = shalt()
        .env("SHALT_HOME", home.path())
        .args(["--root", t.path().to_str().unwrap(), "verify"])
        .output()
        .unwrap();
    let out = format!(
        "{}{}",
        String::from_utf8_lossy(&verify.stdout),
        String::from_utf8_lossy(&verify.stderr)
    );
    assert!(
        !verify.status.success(),
        "verify must fail when scenarios have no real steps:\n{out}"
    );
    assert!(
        out.contains("not backed by") || out.contains("nothing was built"),
        "{out}"
    );
}

#[test]
fn play_exits_nonzero_when_the_product_does_not_change() {
    let t = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    existing_js(t.path());
    let before = fs::read_to_string(t.path().join("src/orders.js")).unwrap();
    let play = shalt()
        .env("SHALT_HOME", home.path())
        .env("OPENAI_API_KEY", "ollama")
        .args([
            "--root",
            t.path().to_str().unwrap(),
            "--backend",
            "openai",
            "--base-url",
            "http://127.0.0.1:9/v1",
            "--model=qwen4-128k:latest",
            "play",
            "--max-steps",
            "2",
        ])
        .output()
        .unwrap();
    let after = fs::read_to_string(t.path().join("src/orders.js")).unwrap();
    assert_eq!(before, after, "failed play must not rewrite product src");
    assert!(
        !play.status.success(),
        "play must exit nonzero when nothing was built:\n{}{}",
        String::from_utf8_lossy(&play.stdout),
        String::from_utf8_lossy(&play.stderr)
    );
}

#[test]
fn approve_yes_without_features_sets_headless_and_exits_nonzero() {
    let t = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    existing_js(t.path());
    let init = shalt()
        .env("SHALT_HOME", home.path())
        .args(["--root", t.path().to_str().unwrap(), "init", "--stack", "javascript"])
        .output()
        .unwrap();
    assert!(init.status.success(), "{}", String::from_utf8_lossy(&init.stderr));
    let approve = shalt()
        .env("SHALT_HOME", home.path())
        .args(["--root", t.path().to_str().unwrap(), "approve", "--yes", "--by", "test"])
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&approve.stdout),
        String::from_utf8_lossy(&approve.stderr)
    );
    assert!(!approve.status.success(), "{text}");
    assert!(text.contains("no feature files"), "{text}");
    assert!(text.contains("headless"), "{text}");
    let play = shalt()
        .env("SHALT_HOME", home.path())
        .args(["--root", t.path().to_str().unwrap(), "play", "--max-steps", "1"])
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&play.stderr);
    assert!(
        !err.contains("needs a TTY"),
        "approve --yes must enable headless even with no features:\n{err}"
    );
}

#[test]
fn play_stops_after_repeated_identical_author_failures() {
    let t = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    existing_js(t.path());
    let wrap = shalt()
        .env("SHALT_HOME", home.path())
        .args(["--root", t.path().to_str().unwrap(), "onboard", t.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        wrap.status.success(),
        "{}{}",
        String::from_utf8_lossy(&wrap.stdout),
        String::from_utf8_lossy(&wrap.stderr)
    );
    let play = shalt()
        .env("SHALT_HOME", home.path())
        .env("OPENAI_API_KEY", "ollama")
        .args([
            "--root",
            t.path().to_str().unwrap(),
            "--backend",
            "openai",
            "--base-url",
            "http://127.0.0.1:9/v1",
            "--model=qwen4-128k:latest",
            "--timeout",
            "2",
            "play",
            "--yolo",
            "--max-steps",
            "12",
        ])
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&play.stdout),
        String::from_utf8_lossy(&play.stderr)
    );
    assert!(!play.status.success(), "{text}");
    assert!(
        text.contains("stopped after 3 identical") || text.matches("PLAY start").count() <= 4,
        "must not burn 12 identical author jobs:\n{text}"
    );
}

#[test]
fn play_without_tty_fails_fast_unless_yolo_or_approve_yes() {
    let t = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    existing_js(t.path());
    let play = shalt()
        .env("SHALT_HOME", home.path())
        .args(["--root", t.path().to_str().unwrap(), "play", "--max-steps", "1"])
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&play.stderr);
    assert!(!play.status.success(), "{err}");
    assert!(
        err.contains("TTY") || err.contains("--yolo") || err.contains("approve --yes"),
        "{err}"
    );
}

#[test]
fn onboard_prompt_takes_leading_dashes_literally() {
    let t = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    existing_js(t.path());
    let out = shalt()
        .env("SHALT_HOME", home.path())
        .env("OPENAI_API_KEY", "ollama")
        .args([
            "--root",
            t.path().to_str().unwrap(),
            "--backend",
            "openai",
            "--base-url",
            "http://127.0.0.1:9/v1",
            "--model=qwen4-128k:latest",
            "onboard",
            t.path().to_str().unwrap(),
            "--prompt=--foo",
        ])
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !text.contains("unexpected argument") && !text.contains("found argument '--foo'"),
        "{text}"
    );
    assert!(
        text.contains("onboarded") || text.contains("127.0.0.1:9") || text.contains("error") || !out.status.success(),
        "{text}"
    );
}

#[test]
fn onboard_honors_base_url_instead_of_api_openai_com() {
    let t = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    existing_js(t.path());
    let out = shalt()
        .env("SHALT_HOME", home.path())
        .env("OPENAI_API_KEY", "ollama")
        .args([
            "--root",
            t.path().to_str().unwrap(),
            "--backend",
            "openai",
            "--base-url",
            "http://127.0.0.1:9/v1",
            "--model=qwen4-128k:latest",
            "onboard",
            t.path().to_str().unwrap(),
            "--prompt",
            "characterize orders",
        ])
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !text.contains("api.openai.com"),
        "onboard must not call api.openai.com when --base-url is set:\n{text}"
    );
}
