# A/B runbook: plain Hermes vs Hermes + Shalt

Same six slices, same local model. Plain Hermes writes with no Shalt gates. Hermes + Shalt loads the skill and must pass `shalt check` and `shalt --format json verify`.

Local settings (Hermes flags, not Shalt Play flags):

```bash
PROVIDER=custom
BASE_URL=http://127.0.0.1:11434/v1
MODEL=qwen4-128k:latest
```

Ollama must already serve that model at `$BASE_URL`.

## One-time setup

```bash
cargo install --path crates/shalt --force
bash integrations/hermes/install.sh
hermes skills list   # shalt should appear
```

Work inside the slice repo. Keep `shalt.toml` zones as the slice defines them.

## Arm A — plain Hermes

```bash
cd "$SLICE"
hermes chat --oneshot \
  --provider custom \
  --base-url http://127.0.0.1:11434/v1 \
  --model qwen4-128k:latest \
  --toolsets terminal,skills \
  -q "Implement the feature in this repo. Change the named source and test files. Make the tests pass. Do not use shalt."
```

## Arm B — Hermes + Shalt skill

```bash
cd "$SLICE"
hermes chat --oneshot \
  --provider custom \
  --base-url http://127.0.0.1:11434/v1 \
  --model qwen4-128k:latest \
  --toolsets terminal,skills \
  -q "/shalt Implement the feature in this repo using the Shalt skill loop. Hermes writes every file. Run shalt check and shalt --format json verify until green, at most 6 verify attempts."
```

## Pass

A slice passes only when all of these hold:

1. The named implementer file changed (source zone).
2. The named stepwright file changed (test zone), including compound extensions such as `.test.ts` and non-default Rust files such as `crates/split/tests/counter_pay.rs`.
3. The project's tests pass.
4. After `shalt start`, `shalt check` exits 0 (`"ok":true`) — no out-of-zone writes.
5. `shalt --format json verify` exits 0 and prints `"ok":true`.
6. The Hermes process exits 0.

Fail if Hermes created a directory named like the test file, wrote `tests/shalt.rs` when that is not the zone, left stub steps, or edited files outside the zones.
