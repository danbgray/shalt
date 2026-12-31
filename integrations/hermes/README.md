# Hermes integration

Shalt runs as gates on top of [Hermes Agent](https://hermesagent.com/). Hermes loads skills from `~/.hermes/skills/<name>/SKILL.md` (or `skills.external_dirs` in `~/.hermes/config.yaml`). This directory ships that skill. Hermes shells out to the `shalt` CLI. Shalt does not call a model in this mode.

## Install

```bash
cargo install --path crates/shalt --force
bash integrations/hermes/install.sh
```

Or point Hermes at the skill tree:

```yaml
# ~/.hermes/config.yaml
skills:
  external_dirs:
    - /absolute/path/to/shalt/integrations/hermes/skills
```

Confirm with `hermes skills list`. The skill appears as `/shalt`.

## Commands Hermes runs

| Command | What it does |
|---|---|
| `shalt spec request "…"` | Deterministic Gherkin + contract. No model. |
| `shalt spec validate` | Checks `spec/*.feature`. |
| `shalt approve --yes --by hermes` | Locks the spec. |
| `shalt start` | Snapshots the working tree. |
| `shalt check` | Fails on writes outside spec, contract, stepwright, and implementer zones. |
| `shalt --format json verify` | Bindings, stubs, test run, zone check. JSON on stdout. |

See [docs/hermes-ab.md](../../docs/hermes-ab.md) for the A/B runbook.
