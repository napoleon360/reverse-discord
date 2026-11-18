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
INTERFACE="${RCORD_UFW_INTERFACE:-}"
if [[ -z "$INTERFACE" && -r "$ENV_FILE" ]]; then
  INTERFACE="$(sed -n 's/^RCORD_UFW_INTERFACE=//p' "$ENV_FILE" | tail -n 1)"
fi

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
if [[ -n "$INTERFACE" && ! "$INTERFACE" =~ ^[A-Za-z0-9_.-]+$ ]]; then
  echo "invalid interface: $INTERFACE" >&2
  exit 1
fi

open_port() {
  if [[ -n "$INTERFACE" ]]; then
    ufw allow in on "$INTERFACE" to any port "$1" proto "$2" comment "$3"
  else
    ufw allow "$1/$2" comment "$3"
  fi
}

ufw default deny incoming
ufw default allow outgoing
ufw default deny routed
ufw limit "${SSH_PORT}/tcp" comment "ssh"
open_port 443 tcp "rcord https"
open_port 443 udp "rcord http3"
open_port "$VOICE_PORT" udp "rcord media"
if [[ "$ALLOW_HTTP" == "1" ]]; then
  open_port 80 tcp "acme http-01 and redirect to https"
else
  ufw delete allow 80/tcp >/dev/null 2>&1 || true
fi
ufw --force enable
ufw status verbose
