//! Exact headless add-feature recipe against a mock OpenAI-compatible backend.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::Command;
use std::thread;
use std::time::Duration;
use tempfile::TempDir;

fn shalt() -> Command {
    Command::new(env!("CARGO_BIN_EXE_shalt"))
}

const IMPL: &str = "web/src/shop/workday/traffic.js";
const STEPS: &str = "rivlet/tests/workday_traffic.steps.js";

fn rivlet_like(root: &std::path::Path, existing_files: bool) {
    fs::create_dir_all(root.join("web/src/shop/workday")).unwrap();
    fs::create_dir_all(root.join("rivlet/tests")).unwrap();
    fs::create_dir_all(root.join("rivlet/src")).unwrap();
    fs::write(
        root.join("web/package.json"),
        r#"{"name":"rivlet-web","type":"module"}"#,
    )
    .unwrap();
    if existing_files {
        fs::write(
            root.join(IMPL),
            "export function workdayTraffic() { return []; }\n",
        )
        .unwrap();
        fs::write(
            root.join(STEPS),
            "import { When, Then } from '@cucumber/cucumber';\nWhen('I open workday', function () {\n  return 'pending';\n});\nThen('I see open work', function () {\n  return 'pending';\n});\n",
        )
        .unwrap();
    }
    fs::write(root.join("rivlet/src/lib.rs"), "pub fn ping() -> i32 { 1 }\n").unwrap();
    fs::write(
        root.join("rivlet/Cargo.toml"),
        "[package]\nname = \"rivlet\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(
        root.join("package.json"),
        r#"{"name":"rivlet-mrp","type":"module","dependencies":{"@cucumber/cucumber":"^11.0.0"}}"#,
    )
    .unwrap();
    fs::write(
        root.join("shalt.toml"),
        r#"[project]
name = "rivlet_mrp"
stack = "javascript"

[zones]
src = ["web/src"]
steps = ["rivlet/tests"]

[zones.implementer]
write = ["web/src/shop/workday/traffic.js"]
read = ["spec", "contract", "web/src/shop/workday/traffic.js"]

[zones.stepwright]
write = ["rivlet/tests/workday_traffic.steps.js", "contract"]
read = ["spec", "rivlet/tests/workday_traffic.steps.js", "contract"]

[ui]
surface = "none"

[model]
timeout = 30
"#,
    )
    .unwrap();
}

fn read_http(stream: &mut std::net::TcpStream) -> String {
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
    String::from_utf8_lossy(&buf).into_owned()
}

fn tool_body(path: &str, content: &str, summary: &str) -> String {
    let args_write = serde_json::json!({"path": path, "content": content}).to_string();
    let args_done = serde_json::json!({"summary": summary}).to_string();
    serde_json::json!({
        "choices": [{
            "message": {
                "role": "assistant",
                "content": "",
                "tool_calls": [
                    {"id": "c1", "type": "function", "function": {"name": "write_file", "arguments": args_write}},
                    {"id": "c2", "type": "function", "function": {"name": "done", "arguments": args_done}}
                ]
            }
        }],
        "usage": {"prompt_tokens": 11, "completion_tokens": 7}
    })
    .to_string()
}

fn done_body(summary: &str) -> String {
    let args_done = serde_json::json!({"summary": summary}).to_string();
    serde_json::json!({
        "choices": [{
            "message": {
                "role": "assistant",
                "content": "",
                "tool_calls": [
                    {"id": "c1", "type": "function", "function": {"name": "done", "arguments": args_done}}
                ]
            }
        }],
        "usage": {"prompt_tokens": 5, "completion_tokens": 3}
    })
    .to_string()
}

fn mock_reply(req: &str) -> String {
    let low = req.to_ascii_lowercase();
    if low.contains("you are the designer") {
        return tool_body(
            "mockups/journeys/workday/storyboard.json",
            r#"{"journey":"workday","kind":"none","spec_hash":"","frames":[]}"#,
            "no ui",
        );
    }
    if low.contains("you are the stepwright") {
        return tool_body(
            STEPS,
            "import assert from 'node:assert/strict';\nimport { When, Then } from '@cucumber/cucumber';\nimport { workdayTraffic } from '../../web/src/shop/workday/traffic.js';\nWhen('I open workday', function () {\n  this.opened = true;\n});\nThen('I see open work', function () {\n  assert.ok(workdayTraffic().includes('open'));\n});\n",
            "steps",
        );
    }
    if low.contains("you are the implementer") {
        return tool_body(
            IMPL,
            "export function workdayTraffic() { return ['open']; }\n",
            "impl",
        );
    }
    if low.contains("you are the test auditor") || low.contains("you are the code auditor") {
        return done_body("PASS");
    }
    tool_body(
        "spec/workday.feature",
        "@epic:workday\nFeature: Workday traffic with no UI\n  Scenario: Lists open work\n    When I open workday\n    Then I see open work\n    #observe: workdayTraffic includes open\n",
        "spec",
    )
}

fn start_mock(timeout_every_call: bool) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        for _ in 0..200 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            if timeout_every_call {
                thread::sleep(Duration::from_secs(3));
                continue;
            }
            let req = read_http(&mut stream);
            let body = mock_reply(&req);
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });
    format!("http://{addr}/v1")
}

fn run(home: &std::path::Path, root: &std::path::Path, args: &[&str]) -> std::process::Output {
    shalt()
        .env("SHALT_HOME", home)
        .env("OPENAI_API_KEY", "ollama")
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

fn assert_no_running(home: &std::path::Path) {
    let jobs = fs::read_to_string(home.join("jobs.json")).unwrap_or_default();
    assert!(
        !jobs.contains("\"status\": \"running\"") && !jobs.contains("\"status\":\"running\""),
        "no job may stay running:\n{jobs}"
    );
}

fn run_recipe(existing_files: bool) {
    let url = start_mock(false);
    let t = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    rivlet_like(t.path(), existing_files);
    npm_install(t.path());
    let root = t.path().to_str().unwrap();
    let before_impl = fs::read_to_string(t.path().join(IMPL)).unwrap_or_default();
    let before_steps = fs::read_to_string(t.path().join(STEPS)).unwrap_or_default();

    let onboard = run(home.path(), t.path(), &["--root", root, "onboard", "."]);
    assert!(onboard.status.success(), "{}", text(&onboard));

    let author = run(
        home.path(),
        t.path(),
        &[
            "--root",
            root,
            "--backend",
            "openai",
            "--base-url",
            &url,
            "--model",
            "x",
            "--timeout",
            "900",
            "author",
            "Add workday traffic counts for open purchase orders. There is no UI.",
        ],
    );
    let author_text = text(&author);
    assert!(author.status.success(), "{author_text}");
    let spec = fs::read_to_string(t.path().join("spec/workday.feature")).unwrap();
    assert!(spec.contains("Scenario:"), "{spec}");
    assert!(
        spec.to_ascii_lowercase().contains("no ui"),
        "spec must say there is no UI:\n{spec}"
    );

    let approve = run(
        home.path(),
        t.path(),
        &["--root", root, "approve", "--yes", "--by", "you"],
    );
    assert!(approve.status.success(), "{}", text(&approve));

    let play = run(
        home.path(),
        t.path(),
        &[
            "--root",
            root,
            "--backend",
            "openai",
            "--base-url",
            &url,
            "--model",
            "x",
            "--timeout",
            "900",
            "play",
            "--max-steps",
            "40",
        ],
    );
    let play_text = text(&play);
    assert!(
        !play_text.contains("model switched"),
        "play must rebind the CLI model:\n{play_text}"
    );
    assert!(
        !play_text.contains("File exists"),
        "file zones must not be turned into directories:\n{play_text}"
    );
    assert!(
        !play_text.contains("stage=design"),
        "no-UI spec must skip mockups:\n{play_text}"
    );
    assert!(play.status.success(), "{play_text}");

    let after_impl = fs::read_to_string(t.path().join(IMPL)).unwrap();
    let after_steps = fs::read_to_string(t.path().join(STEPS)).unwrap();
    assert_ne!(before_impl, after_impl, "implementer must write {IMPL}");
    assert_ne!(before_steps, after_steps, "stepwright must write {STEPS}");
    assert!(after_impl.contains("open"), "{after_impl}");
    assert!(
        after_steps.contains("assert.ok"),
        "step bodies must not stay stubs:\n{after_steps}"
    );
    assert!(
        !after_steps.contains("pending"),
        "step bodies must not stay stubs:\n{after_steps}"
    );
    assert!(
        !t.path().join("mockups").exists()
            || fs::read_dir(t.path().join("mockups"))
                .map(|d| d.count() == 0)
                .unwrap_or(true),
        "no-UI play must not draw mockups"
    );
    assert!(
        !t.path()
            .join("rivlet/tests/playday-orders.steps.js")
            .exists(),
        "scaffold must not invent a journey steps file outside the write zone"
    );
    assert_no_running(home.path());

    let verify = run(home.path(), t.path(), &["--root", root, "verify"]);
    assert!(verify.status.success(), "{}", text(&verify));
}

#[test]
fn recipe_existing_file_zones_no_ui() {
    run_recipe(true);
}

#[test]
fn recipe_new_file_zones_no_ui() {
    run_recipe(false);
}

#[test]
fn play_stops_after_three_timeouts() {
    let url = start_mock(true);
    let t = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    rivlet_like(t.path(), true);
    fs::create_dir_all(t.path().join("spec")).unwrap();
    fs::write(
        t.path().join("spec/workday.feature"),
        "@epic:workday\nFeature: Workday traffic with no UI\n  Scenario: Lists open work\n    When I open workday\n    Then I see open work\n    #observe: workdayTraffic includes open\n",
    )
    .unwrap();
    let root = t.path().to_str().unwrap();
    let onboard = run(home.path(), t.path(), &["--root", root, "onboard", "."]);
    assert!(onboard.status.success(), "{}", text(&onboard));
    let approve = run(
        home.path(),
        t.path(),
        &["--root", root, "approve", "--yes", "--by", "you"],
    );
    assert!(approve.status.success(), "{}", text(&approve));
    let play = run(
        home.path(),
        t.path(),
        &[
            "--root",
            root,
            "--backend",
            "openai",
            "--base-url",
            &url,
            "--model",
            "x",
            "--timeout",
            "1",
            "play",
            "--max-steps",
            "40",
        ],
    );
    let play_text = text(&play);
    assert!(!play.status.success(), "{play_text}");
    let timeouts = play_text.matches("PLAY failed stage=").count();
    assert!(
        timeouts <= 3,
        "Play must stop within 3 timeout attempts, saw {timeouts}:\n{play_text}"
    );
    assert!(
        play_text.contains("stopped after 3 identical"),
        "{play_text}"
    );
    assert_no_running(home.path());
}
