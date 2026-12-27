#!/usr/bin/env bash
set -euo pipefail

SOURCE=/etc/rcord/rcord.env
TARGET=/etc/rcord/rcord-voice.env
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

if [[ ! -r "$SOURCE" ]]; then
  echo "$SOURCE is not readable: the settings of the voice relay cannot be copied" >&2
  exit 1
fi
umask 077
wanted="$(IFS='|'; echo "${NAMES[*]}")"
grep -E "^[[:space:]]*($wanted)=" "$SOURCE" > "$TARGET.new" || [[ $? -eq 1 ]]
chmod 0600 "$TARGET.new"
mv -f "$TARGET.new" "$TARGET"
