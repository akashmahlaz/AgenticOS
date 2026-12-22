#!/usr/bin/env bash
# Run on the VM as root: install build tools and Rust if missing, fetch AgenticOS
# into /opt/agenticos at the given ref, and install or update agenticd.
# Usage: AGENTICOS_REF=main bash vm-bootstrap.sh
set -euo pipefail
REF=${AGENTICOS_REF:-main}
REPO=${AGENTICOS_REPO:-https://github.com/akashmahlaz/AgenticOS}
DIR=/opt/agenticos

export DEBIAN_FRONTEND=noninteractive
if ! command -v git >/dev/null || ! command -v cc >/dev/null || ! command -v curl >/dev/null; then
  apt-get update -q
  apt-get install -yq git build-essential curl ca-certificates
fi
if [[ ! -x "$HOME/.cargo/bin/cargo" ]] && ! command -v cargo >/dev/null; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
fi
# shellcheck disable=SC1091
[[ -f "$HOME/.cargo/env" ]] && . "$HOME/.cargo/env"

if [[ -d "$DIR/.git" ]]; then
  git -C "$DIR" fetch --quiet origin "$REF"
  git -C "$DIR" checkout --quiet --force FETCH_HEAD
else
  git clone --quiet "$REPO" "$DIR"
  git -C "$DIR" checkout --quiet "$REF"
fi
echo "AgenticOS at $(git -C "$DIR" rev-parse --short HEAD)"

cd "$DIR/linux-vps/agenticd"
./scripts/install.sh
