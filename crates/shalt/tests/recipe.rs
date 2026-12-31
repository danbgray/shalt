//! Exact headless add-feature recipe against a mock OpenAI-compatible backend.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::Command;
use std::thread;
use tempfile::TempDir;

fn shalt() -> Command {
    Command::new(env!("CARGO_BIN_EXE_shalt"))
}

fn rivlet_like(root: &std::path::Path) {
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
        "[project]\nname = \"rivlet_mrp\"\nstack = \"javascript\"\n\n[zones]\nsrc = [\"web/src/shop/workday\"]\nsteps = [\"rivlet/tests\"]\n\n[zones.implementer]\nwrite = [\"web/src/shop/workday\"]\nread = [\"spec\", \"contract\", \"web/src/shop/workday\"]\n\n[zones.stepwright]\nwrite = [\"rivlet/tests\", \"contract\"]\nread = [\"spec\", \"rivlet/tests\", \"contract\"]\n\n[model]\ntimeout = 30\n",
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
            "rivlet/tests/workday.steps.js",
            "import assert from 'node:assert/strict';\nimport { When, Then } from '@cucumber/cucumber';\nimport { workdayTraffic } from '../../web/src/shop/workday/traffic.js';\nWhen('I open workday', function () {\n  this.opened = true;\n});\nThen('I see open work', function () {\n  assert.ok(workdayTraffic().includes('open'));\n});\n",
            "steps",
        );
    }
    if low.contains("you are the implementer") {
        return tool_body(
            "web/src/shop/workday/traffic.js",
            "export function workdayTraffic() { return ['open']; }\n",
            "impl",
        );
    }
    if low.contains("you are the test auditor") || low.contains("you are the code auditor") {
        return done_body("PASS");
    }
    tool_body(
        "spec/workday.feature",
        "@epic:workday\nFeature: Workday traffic\n  Scenario: Lists open work\n    When I open workday\n    Then I see open work\n    #observe: workdayTraffic includes open\n",
        "spec",
    )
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

#[test]
fn headless_add_feature_recipe_on_monorepo_mock() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        for _ in 0..80 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let req = read_http(&mut stream);
            let body = mock_reply(&req);
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });

    let t = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    rivlet_like(t.path());
    let npm = Command::new("npm")
        .args(["install", "--no-fund", "--no-audit"])
        .current_dir(t.path())
        .output()
        .unwrap();
    assert!(
        npm.status.success(),
        "npm install cucumber failed:\n{}{}",
        String::from_utf8_lossy(&npm.stdout),
        String::from_utf8_lossy(&npm.stderr)
    );

    let url = format!("http://{addr}/v1");
    let root = t.path().to_str().unwrap();
    let before = fs::read_to_string(t.path().join("web/src/shop/workday/traffic.js")).unwrap();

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
            "--model=qwen4-128k:latest",
            "--timeout",
            "900",
            "author",
            "Add workday traffic counts for open purchase orders.",
        ],
    );
    let author_text = text(&author);
    assert!(author.status.success(), "{author_text}");
    assert!(
        !author_text.contains("repaired spec with a Scenario skeleton"),
        "{author_text}"
    );
    let spec = fs::read_to_string(t.path().join("spec/workday.feature")).unwrap();
    assert!(spec.contains("Scenario:"), "{spec}");

    let approve = run(
        home.path(),
        t.path(),
        &["--root", root, "approve", "--yes", "--by", "test"],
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
            "--model=qwen4-128k:latest",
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
    assert!(play.status.success(), "{play_text}");

    let after = fs::read_to_string(t.path().join("web/src/shop/workday/traffic.js")).unwrap();
    assert_ne!(before, after, "play must change nested product code");
    assert!(after.contains("open"), "{after}");

    let jobs = fs::read_to_string(home.path().join("jobs.json")).unwrap_or_default();
    assert!(
        !jobs.contains("\"status\": \"running\"") && !jobs.contains("\"status\":\"running\""),
        "no job may stay running:\n{jobs}"
    );

    let verify = run(home.path(), t.path(), &["--root", root, "verify"]);
    assert!(verify.status.success(), "{}", text(&verify));
}
