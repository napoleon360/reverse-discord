#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
target_dir="${root}/target/denoise-wasm"
output="${root}/apps/desktop/ui/src/lib/audio/rcord-denoise.wasm"
digest="${output}.sha256"
cargo_home="${CARGO_HOME:-${HOME}/.cargo}"
native_root="${root}"
native_home="${cargo_home}"
if command -v cygpath >/dev/null 2>&1; then
  native_root="$(cygpath -w "${root}")"
  native_home="$(cygpath -w "${cargo_home}")"
fi

rustup target add wasm32-unknown-unknown >/dev/null

export CARGO_TARGET_DIR="${target_dir}"
export SOURCE_DATE_EPOCH=0
export RUSTFLAGS="--remap-path-prefix=${native_root}=/rcord --remap-path-prefix=${native_home}=/cargo -C target-feature=+simd128"

cargo build \
  --manifest-path "${root}/Cargo.toml" \
  --package rcord-denoise-wasm \
  --target wasm32-unknown-unknown \
  --profile wasm-denoise \
  --locked

cp "${target_dir}/wasm32-unknown-unknown/wasm-denoise/rcord_denoise_wasm.wasm" "${output}"
sum="$(sha256sum "${output}" | cut -d' ' -f1)"
printf '%s  rcord-denoise.wasm\n' "${sum}" > "${digest}"
printf 'rustc : %s\n' "$(rustc --version)"
printf 'SHA-256 : %s\n' "${sum}"
