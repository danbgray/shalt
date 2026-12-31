#!/usr/bin/env bash
# Install the Shalt skill into Hermes Agent.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
DEST="${HERMES_SKILLS_DIR:-$HOME/.hermes/skills}/shalt"
mkdir -p "$DEST"
cp "$ROOT/integrations/hermes/skills/shalt/SKILL.md" "$DEST/SKILL.md"
echo "installed Shalt skill at $DEST"
echo "optional: add this repo's integrations/hermes/skills to skills.external_dirs in ~/.hermes/config.yaml"
