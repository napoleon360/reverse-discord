#!/usr/bin/env bash
set -euo pipefail

ENV_FILE="${RCORD_ENV_FILE:-/etc/rcord/rcord.env}"
VOICE_PORT="${RCORD_VOICE_PUBLIC_PORT:-${RCORD_VOICE_PORT:-}}"
if [[ -z "$VOICE_PORT" && -r "$ENV_FILE" ]]; then
  VOICE_PORT="$(sed -n 's/^RCORD_VOICE_PUBLIC_PORT=//p' "$ENV_FILE" | tail -n 1)"
fi
VOICE_PORT="${VOICE_PORT:-50000}"
SSH_PORT="${RCORD_SSH_PORT:-22}"
ALLOW_HTTP="${RCORD_ALLOW_HTTP:-0}"

port_number() {
  [[ "$1" =~ ^[0-9]+$ ]] && (( "$1" >= 1 && "$1" <= 65535 ))
}

if [[ "$(id -u)" -ne 0 ]]; then
  echo "ufw-rules.sh must run as root" >&2
  exit 1
fi
if ! command -v ufw >/dev/null 2>&1; then
  echo "ufw is missing: apt install ufw" >&2
  exit 1
fi
for port in "$VOICE_PORT" "$SSH_PORT"; do
  if ! port_number "$port"; then
    echo "invalid port: $port" >&2
    exit 1
  fi
done

ufw default deny incoming
ufw default allow outgoing
ufw default deny routed
ufw limit "${SSH_PORT}/tcp" comment "ssh"
ufw allow 443/tcp comment "rcord https"
ufw allow 443/udp comment "rcord http3"
ufw allow "${VOICE_PORT}/udp" comment "rcord media"
if [[ "$ALLOW_HTTP" == "1" ]]; then
  ufw allow 80/tcp comment "acme http-01 and redirect"
else
  ufw delete allow 80/tcp >/dev/null 2>&1 || true
fi
ufw --force enable
ufw status verbose
