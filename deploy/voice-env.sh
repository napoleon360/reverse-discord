#!/usr/bin/env bash
set -euo pipefail

SOURCE="${RCORD_ENV_FILE:-/etc/rcord/rcord.env}"
TARGET="${RCORD_VOICE_ENV_FILE:-/etc/rcord/rcord-voice.env}"
NAMES=(
  RCORD_VOICE_BIND
  RCORD_VOICE_CONTROL_BIND
  RCORD_VOICE_PUBLIC_ADDR
  RCORD_VOICE_PUBLIC_PORT
  RCORD_VOICE_TOKEN_SECRET
  RCORD_VOICE_LAYER_MAX_KBPS
  RCORD_VOICE_EGRESS_MAX_KBPS
  RCORD_PUBLIC_HOST
  RUST_LOG
)

keep_previous() {
  echo "$1" >&2
  rm -f "$TARGET.new" || true
  if [[ -s "$TARGET" ]]; then
    echo "the voice relay starts with the settings copied before, in $TARGET" >&2
    exit 0
  fi
  exit 1
}

if [[ ! -r "$SOURCE" ]]; then
  keep_previous "$SOURCE is not readable: the settings of the voice relay cannot be copied"
fi
umask 077
wanted="$(IFS='|'; echo "${NAMES[*]}")"
if ! { grep -E "^[[:space:]]*($wanted)=" "$SOURCE" > "$TARGET.new" || [[ $? -eq 1 ]]; } \
  || ! chmod 0600 "$TARGET.new" \
  || ! mv -f "$TARGET.new" "$TARGET"; then
  keep_previous "the settings of the voice relay cannot be written to $TARGET"
fi
