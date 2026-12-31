---
name: shalt
description: Drive English to Gherkin to tests to code with Shalt gates. Hermes writes every file and is the only model caller. Use when the user asks for Shalt, BDD, a feature slice, or Hermes plus Shalt.
version: 1.0.0
author: shalt
license: MIT
platforms: [linux, macos, windows]
metadata:
  hermes:
    tags: [shalt, bdd, tdd, gherkin, zones]
    category: software-development
    requires_toolsets: [terminal]
---

# Shalt gates for Hermes

Hermes is the only writer and the only model caller. Shalt does not Play, scaffold, draw mockups, or call a model in this mode. Shalt stamps the spec, snapshots the tree, rejects out-of-zone writes, runs the bound tests, and prints JSON.

## When to use

The user wants a feature implemented under Shalt zones, or an A/B slice of plain Hermes versus Hermes plus this skill.

## Setup

```bash
command -v shalt || cargo install --path crates/shalt --force
ROOT="${SHALT_ROOT:-$PWD}"
```

Read `shalt.toml`. The stepwright write zone is the test file or directory. The implementer write zone is the source file or directory. A path with an extension, including `.test.ts`, `.spec.ts`, `.test.js`, and `.rs`, is a **file**. Write that file. Do not create a directory with that name.

## Loop

Bound the loop to **6** verify attempts. Stop early when verify is green.

1. Spec. Either run `shalt --root "$ROOT" spec request "<feature request>"` and then rewrite `spec/*.feature` into real scenarios, or write the feature yourself. Every scenario needs When, Then, and `#observe:`. Then run `shalt --root "$ROOT" spec validate`. Fix until `"ok":true`.
2. Approve: `shalt --root "$ROOT" approve --yes --by hermes`.
3. Snapshot: `shalt --root "$ROOT" start`.
4. Read the approved spec. Write step definitions only in the stepwright zone (and `contract/` if needed). Bind every scenario. No `pending`, `todo!()`, or empty bodies.
5. Run `shalt --root "$ROOT" check`. If `"ok":false`, revert the out-of-zone paths and rewrite inside the zones.
6. Implement only in the implementer zone. Do not edit the test file.
7. Run `shalt --root "$ROOT" check` again, then `shalt --root "$ROOT" --format json verify`.
8. If verify is not green, read `problems`, fix inside the zones, and repeat from step 5. After 6 failed verifies, stop and report the JSON.

## Zones

- Spec and contract: `spec/`, `contract/`.
- Tests: the configured stepwright write paths.
- Source: the configured implementer write paths.
- Anything else is an out-of-zone write. `shalt check` fails and names the paths.

## Rust

If the stepwright zone is a file such as `crates/split/tests/counter_pay.rs`, write that file. `fn main` must write cucumber JSON to `SHALT_REPORT` and run `SHALT_SPEC` (Shalt sets both). Do not write `tests/shalt.rs` unless that is the configured zone.

## JavaScript / TypeScript

Cucumber steps may live in a `.test.ts` file. Keep ESM `Given`/`When`/`Then` from `@cucumber/cucumber`. Import the implementer module. Assert with `node:assert/strict`.

## Verification

Pass only when:

- `shalt check` prints `"ok":true`
- `shalt --format json verify` prints `"ok":true` and exits 0
- the named implementer and stepwright files changed
- no path outside the zones changed after `shalt start`

## Pitfalls

- Do not run `shalt play`, `shalt do`, `shalt author`, or any command that calls a model.
- Do not treat `applyReassign.test.ts` as a directory.
- Do not leave stub step bodies and call verify.
- Do not edit tests from the implementer step.
