#!/usr/bin/env bash
# Friday server setup for Arch Linux.
# Copyright (c) 2026 Dhruv Chawla
# SPDX-License-Identifier: MIT
#
# Sets up the Arch laptop as Friday's server: Tailscale, Docker, Caddy,
# Ollama, and fridayd as a systemd *user* service listening on Tailscale only.
# Safe to run again: every step checks first and asks before changing anything.
# Guide: docs/SERVER_SETUP.md
#
# Usage: server/setup-arch.sh [--yes]     (--yes answers every question with yes)

set -euo pipefail

ASSUME_YES=0
[[ "${1:-}" == "--yes" ]] && ASSUME_YES=1

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MODEL="${FRIDAY_MODEL:-qwen2.5:7b-instruct}"
BIN_DIR="$HOME/.local/bin"
UNIT_DIR="$HOME/.config/systemd/user"

say()  { printf '\n\033[1m==> %s\033[0m\n' "$*"; }
note() { printf '    %s\n' "$*"; }

ask() {
  if (( ASSUME_YES )); then return 0; fi
  local reply
  read -r -p "    $1 [y/N] " reply
  [[ "$reply" =~ ^[Yy]$ ]]
}

have() { command -v "$1" >/dev/null 2>&1; }

if [[ "$(id -u)" -eq 0 ]]; then
  echo "Run this as your normal user, not root. It uses sudo only where needed." >&2
  exit 1
fi
if ! have pacman; then
  echo "This script is for Arch Linux (pacman not found)." >&2
  exit 1
fi

# 1. Packages ---------------------------------------------------------------
say "1/6 Packages: tailscale, docker, docker-compose, caddy, ollama"
missing=()
for pkg in tailscale docker docker-compose caddy ollama; do
  pacman -Qi "$pkg" >/dev/null 2>&1 || missing+=("$pkg")
done
if (( ${#missing[@]} == 0 )); then
  note "All installed."
elif ask "Install ${missing[*]} with pacman?"; then
  sudo pacman -S --needed "${missing[@]}"
else
  note "Skipped. Friday needs these; run the script again later."
fi

# 2. System services ----------------------------------------------------------
say "2/6 Services: tailscaled, docker, ollama"
for svc in tailscaled docker ollama; do
  if systemctl is-enabled --quiet "$svc" 2>/dev/null && systemctl is-active --quiet "$svc"; then
    note "$svc is running."
  elif ask "Enable and start $svc?"; then
    sudo systemctl enable --now "$svc"
  fi
done
if grep -qw docker <<<"$(id -nG "$USER")"; then
  note "You are already in the docker group."
else
  note "Being in the docker group is the same as having root on this machine."
  if ask "Add $USER to the docker group (needed to run your apps without sudo)?"; then
    sudo usermod -aG docker "$USER"
    note "Log out and back in for this to take effect."
  fi
fi

# 3. Tailscale ----------------------------------------------------------------
say "3/6 Tailscale"
if have tailscale && tailscale status >/dev/null 2>&1; then
  note "Connected as $(tailscale ip -4 2>/dev/null | head -n1)."
elif have tailscale && ask "Log this laptop in to Tailscale now (opens a login link)?"; then
  sudo tailscale up
else
  note "Skipped. fridayd will only listen on 127.0.0.1 until Tailscale is up."
fi

# 4. fridayd ------------------------------------------------------------------
say "4/6 fridayd"
if [[ -x "$BIN_DIR/fridayd" ]]; then
  note "Installed: $("$BIN_DIR/fridayd" version)"
fi
if have cargo && ask "Build fridayd from $REPO_DIR/core and install it to $BIN_DIR?"; then
  (cd "$REPO_DIR/core" && cargo build --release --locked)
  mkdir -p "$BIN_DIR"
  install -m 0755 "$REPO_DIR/core/target/release/fridayd" "$BIN_DIR/fridayd"
  note "Installed: $("$BIN_DIR/fridayd" version)"
elif ! have cargo; then
  note "Rust is not installed (sudo pacman -S rustup && rustup default stable), so fridayd was not built."
fi

# 5. fridayd as a user service -----------------------------------------------
say "5/6 fridayd service (runs in the background, on Tailscale only)"
unit="$UNIT_DIR/fridayd.service"
if [[ -f "$unit" ]]; then
  note "Service file exists: $unit"
elif [[ -x "$BIN_DIR/fridayd" ]] && ask "Create the fridayd user service?"; then
  mkdir -p "$UNIT_DIR"
  cat > "$unit" <<UNIT
[Unit]
Description=Friday Core server
After=network-online.target

[Service]
ExecStart=$BIN_DIR/fridayd serve --tailnet
Restart=on-failure
RestartSec=5

[Install]
WantedBy=default.target
UNIT
  systemctl --user daemon-reload
  systemctl --user enable --now fridayd
  note "Started. Logs: journalctl --user -u fridayd -f"
fi
if [[ -f "$unit" ]] && ! grep -q yes <<<"$(loginctl show-user "$USER" -p Linger 2>/dev/null)"; then
  if ask "Keep fridayd running when you are logged out (loginctl enable-linger)?"; then
    sudo loginctl enable-linger "$USER"
  fi
fi

# 6. Friday's brain -----------------------------------------------------------
say "6/6 Ollama model: $MODEL"
if have ollama && grep -qx "$MODEL" <<<"$(ollama list 2>/dev/null | awk '{print $1}')"; then
  note "Already downloaded."
elif have ollama && ask "Download $MODEL now (about 4.7 GB)?"; then
  ollama pull "$MODEL"
fi

say "Done"
note "From your Mac: fridayd server status   (task T63)"
note "The API token is in ~/.local/share/friday/api-token on this laptop. Never share it."
