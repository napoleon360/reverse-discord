#!/usr/bin/env bash
set -euo pipefail
HOST="${1:?usage: deploy-pi.sh user@pi}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cross build --release --target aarch64-unknown-linux-gnu -p rcord-server -p rcord-voice
scp "$ROOT/target/aarch64-unknown-linux-gnu/release/rcord-server" \
    "$ROOT/target/aarch64-unknown-linux-gnu/release/rcord-voice" \
    "$HOST:/opt/rcord/"
scp -r "$ROOT/deploy/systemd" "$HOST:/tmp/rcord-systemd"
ssh "$HOST" 'sudo cp /tmp/rcord-systemd/*.service /etc/systemd/system/ && sudo systemctl daemon-reload && sudo systemctl restart rcord-server rcord-voice'
