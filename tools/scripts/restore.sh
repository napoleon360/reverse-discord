#!/usr/bin/env bash
set -euo pipefail

RCORD_HOME="${RCORD_HOME:-/opt/rcord}"
ENV_FILE="${RCORD_ENV_FILE:-/etc/rcord/rcord.env}"
RCORD_USER="${RCORD_USER:-rcord}"
SERVICE="${RCORD_SERVICE:-rcord-server}"

usage() {
  echo "usage: restore.sh <backup directory> --yes" >&2
  exit 2
}

[[ $# -eq 2 ]] || usage
directory="$1"
[[ "$2" == "--yes" ]] || usage

if [[ "$(id -u)" -ne 0 ]]; then
  echo "restore.sh must run as root: it stops and starts $SERVICE" >&2
  exit 1
fi
if [[ ! -f "$directory/manifest.json" || ! -f "$directory/rcord.db" || ! -f "$directory/files.tar" ]]; then
  echo "not an rcord backup directory: $directory" >&2
  exit 1
fi
if [[ ! -r "$ENV_FILE" ]]; then
  echo "cannot read $ENV_FILE" >&2
  exit 1
fi
set -a
. "$ENV_FILE"
set +a

directory="$(cd "$directory" && pwd)"
systemctl stop "$SERVICE"
if ! runuser -u "$RCORD_USER" -- env RUST_LOG=off "$RCORD_HOME/rcord-cli" admin restore "$directory" --yes; then
  echo "restore failed; $SERVICE stays stopped" >&2
  exit 1
fi
systemctl start "$SERVICE"
systemctl --no-pager --lines=0 status "$SERVICE"
