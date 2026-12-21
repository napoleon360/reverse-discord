#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
target_dir="${root}/target/mls-wasm"
staging="${target_dir}/bindgen"
output="${root}/apps/desktop/ui/src/lib/mls"
esbuild="${root}/apps/desktop/ui/node_modules/.bin/esbuild"
cargo_home="${CARGO_HOME:-${HOME}/.cargo}"
native_root="${root}"
native_home="${cargo_home}"
if command -v cygpath >/dev/null 2>&1; then
  native_root="$(cygpath -w "${root}")"
  native_home="$(cygpath -w "${cargo_home}")"
fi

expected_rustc="rustc 1.99.1"
expected_bindgen="wasm-bindgen 0.2.130"
expected_esbuild="0.25.12"
actual_rustc="$(rustc --version)"
if [ "${actual_rustc#"${expected_rustc} "}" = "${actual_rustc}" ]; then
  printf '%s attendu pour retrouver l empreinte enregistrée, trouvé : %s\n' "${expected_rustc}" "${actual_rustc}" >&2
  exit 1
fi
if [ "$(wasm-bindgen --version)" != "${expected_bindgen}" ]; then
  printf 'wasm-bindgen-cli 0.2.130 attendu : cargo install wasm-bindgen-cli --version 0.2.130 --locked\n' >&2
  exit 1
fi
if [ ! -x "${esbuild}" ]; then
  printf 'esbuild absent : npm ci dans apps/desktop/ui\n' >&2
  exit 1
fi
if [ "$("${esbuild}" --version)" != "${expected_esbuild}" ]; then
  printf 'esbuild %s attendu (celui de apps/desktop/ui/package-lock.json)\n' "${expected_esbuild}" >&2
  exit 1
fi

rustup target add wasm32-unknown-unknown >/dev/null

export CARGO_TARGET_DIR="${target_dir}"
export SOURCE_DATE_EPOCH=0
export RUSTFLAGS="--remap-path-prefix=${native_root}=/rcord --remap-path-prefix=${native_home}=/cargo"

cargo build \
  --manifest-path "${root}/Cargo.toml" \
  --package rcord-mls-wasm \
  --target wasm32-unknown-unknown \
  --profile wasm-mls \
  --locked

rm -rf "${staging}"
mkdir -p "${staging}" "${output}"
wasm-bindgen \
  --target web \
  --no-typescript \
  --remove-name-section \
  --remove-producers-section \
  --out-dir "${staging}" \
  "${target_dir}/wasm32-unknown-unknown/wasm-mls/rcord_mls_wasm.wasm"

"${esbuild}" "${staging}/rcord_mls_wasm.js" \
  --format=esm \
  --legal-comments=none \
  --minify-whitespace \
  --log-level=warning \
  --outfile="${output}/rcord_mls_wasm.js"
cp "${staging}/rcord_mls_wasm_bg.wasm" "${output}/rcord_mls_wasm_bg.wasm"

cd "${output}"
: > rcord-mls.sha256
for file in rcord_mls_wasm_bg.wasm rcord_mls_wasm.js; do
  printf '%s  %s\n' "$(sha256sum "${file}" | cut -d' ' -f1)" "${file}" >> rcord-mls.sha256
done
printf '%s, %s, esbuild %s\n' "${actual_rustc}" "${expected_bindgen}" "${expected_esbuild}"
cat rcord-mls.sha256
