#!/usr/bin/env bash
set -euo pipefail
# Compile server binaries for Raspberry Pi 4 (aarch64).
cross build --release --target aarch64-unknown-linux-gnu -p rcord-server -p rcord-voice
echo "binaries: target/aarch64-unknown-linux-gnu/release/rcord-server"
echo "          target/aarch64-unknown-linux-gnu/release/rcord-voice"
