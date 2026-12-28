#!/usr/bin/env bash
# check_version_sync.sh — Verify Cargo.toml version matches CLAUDE.md claims
# V27 A4 prevention layer (§6.8 Rule 3)

set -euo pipefail

CARGO_VER=$(grep '^version' Cargo.toml | head -1 | sed 's/version = "\(.*\)"/\1/')
# sed, not `grep -oP`: the grep of macOS has no -P, and the script ended
# there without a message.
CLAUDE_VER=$(sed -n 's/^\*CLAUDE\.md Version: \([0-9.]*\).*/\1/p' CLAUDE.md | head -1)

echo "Cargo.toml version: $CARGO_VER"
echo "CLAUDE.md version:  $CLAUDE_VER"

# Compare major version
CARGO_MAJOR=$(echo "$CARGO_VER" | cut -d. -f1)
CLAUDE_MAJOR=$(echo "$CLAUDE_VER" | cut -d. -f1)

if [ "$CARGO_MAJOR" != "$CLAUDE_MAJOR" ]; then
    echo "FAIL: Cargo.toml major ($CARGO_MAJOR) != CLAUDE.md major ($CLAUDE_MAJOR)"
    exit 1
fi

echo "PASS: Version sync OK (major $CARGO_MAJOR)"

# The licence of fj is the one in Cargo.toml. Package definitions and the
# website said MIT for years (HONEST_AUDIT_V37 examples-docs-12, -4).
# editors/ is not checked: the editor extensions carry their own LICENSE.
CARGO_LICENSE=$(grep '^license' Cargo.toml | head -1 | sed 's/license = "\(.*\)"/\1/')
STALE=$(grep -rnE 'license "MIT"|licenses\.mit|MIT License|"license": *"MIT"' \
    packaging snap website 2>/dev/null || true)
if [ "$CARGO_LICENSE" != "Apache-2.0" ] || [ -n "$STALE" ]; then
    echo "FAIL: Cargo.toml says '$CARGO_LICENSE'; these files name another licence:"
    echo "$STALE"
    exit 1
fi
echo "PASS: Licence statements agree ($CARGO_LICENSE)"

# The website states the release it describes.
if ! grep -q "v$CARGO_VER" website/index.html; then
    echo "FAIL: website/index.html does not mention v$CARGO_VER"
    exit 1
fi
echo "PASS: website/index.html names v$CARGO_VER"
