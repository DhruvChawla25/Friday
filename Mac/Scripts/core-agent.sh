#!/usr/bin/env bash
# Copyright (c) 2026 Dhruv Chawla · SPDX-License-Identifier: MIT
#
# Turns the link between the Friday app and Friday Core on or off:
#   Scripts/core-agent.sh on | off | status
#
# "on" builds fridayd, signs it with "Friday Local Signing" (the same identity
# as the app, so the two can check each other), and registers a LaunchAgent for
# you only. macOS starts Core when the app first asks for it. No admin password.
#
# Why a script and not SMAppService: macOS only lets a sandboxed app register
# helpers that are sandboxed too, and Core cannot be. See docs/CORE_LINK.md.
set -euo pipefail
cd "$(dirname "$0")/.."

LABEL=com.dhruvchawla.friday.core
NAME="Friday Local Signing"
KC="$HOME/Library/Keychains/friday-signing.keychain-db"
PASSFILE="$HOME/.config/friday/signing-keychain-password"
BIN="$HOME/Library/Application Support/Friday/bin/fridayd"
PLIST="$HOME/Library/LaunchAgents/$LABEL.plist"
AI="$HOME/Library/Application Support/Friday/ai"
DOMAIN="gui/$(id -u)"

case "${1:-}" in
  on)
    if ! [ -f "$KC" ] || ! security find-identity -p codesigning "$KC" | grep -q "$NAME"; then
      echo "✘ No \"$NAME\" identity. Run Scripts/setup-local-signing.sh once first." >&2
      exit 1
    fi
    cargo build --release --locked -j2 --manifest-path ../core/Cargo.toml
    launchctl bootout "$DOMAIN/$LABEL" 2>/dev/null || true
    mkdir -p "$(dirname "$BIN")" "$(dirname "$PLIST")"
    # A new file, not an overwrite: macOS caches signatures per file.
    rm -f "$BIN"
    cp ../core/target/release/fridayd "$BIN"
    security unlock-keychain -p "$(cat "$PASSFILE")" "$KC"
    codesign --force --sign "$NAME" --keychain "$KC" --identifier "$LABEL" \
      --options runtime --timestamp=none "$BIN"
    codesign --verify --strict "$BIN"
    # The brain's prompts, so Core does not need this folder afterwards.
    mkdir -p "$AI/prompts"
    cp ../ai/prompts/*.md "$AI/prompts/"
    cp "LaunchAgents/$LABEL.plist" "$PLIST"
    plutil -insert EnvironmentVariables -dictionary "$PLIST"
    plutil -insert EnvironmentVariables.FRIDAY_AI_DIR -string "$AI" "$PLIST"
    # Not plutil -replace: on an array item it inserts and leaves the placeholder.
    /usr/libexec/PlistBuddy -c "Set :ProgramArguments:0 $BIN" "$PLIST"
    if grep -q "@FRIDAYD@" "$PLIST"; then
      echo "✘ Could not write $PLIST" >&2
      exit 1
    fi
    launchctl bootstrap "$DOMAIN" "$PLIST"
    echo "✔ Friday Core is on. The Friday app must be installed with \"make install\" to reach it."
    ;;
  off)
    launchctl bootout "$DOMAIN/$LABEL" 2>/dev/null || true
    rm -f "$PLIST" "$BIN"
    echo "✔ Friday Core is off. Your tasks are kept."
    ;;
  status)
    launchctl print "$DOMAIN/$LABEL" 2>/dev/null | grep -E '^\s(state|program|last exit code)' || echo "Friday Core is off."
    ;;
  *)
    echo "USAGE: Scripts/core-agent.sh on | off | status" >&2
    exit 2
    ;;
esac
