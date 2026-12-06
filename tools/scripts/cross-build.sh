#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
cross build --release --target aarch64-unknown-linux-gnu -p rcord-server -p rcord-voice -p rcord-cli
for binary in rcord-server rcord-voice rcord-cli; do
  echo "binary: target/aarch64-unknown-linux-gnu/release/$binary"
done
