#!/usr/bin/env bash
set -euo pipefail

RCORD_HOME="${RCORD_HOME:-/opt/rcord}"
ENV_FILE="${RCORD_ENV_FILE:-/etc/rcord/rcord.env}"
KEEP="${RCORD_BACKUP_KEEP:-7}"
COPY_TO="${RCORD_BACKUP_COPY_TO:-}"

if ! [[ "$KEEP" =~ ^[0-9]+$ ]] || (( KEEP < 1 )); then
  echo "RCORD_BACKUP_KEEP must be a positive integer, got $KEEP" >&2
  exit 2
fi
if [[ -z "${DATABASE_URL:-}" ]]; then
  if [[ ! -r "$ENV_FILE" ]]; then
    echo "DATABASE_URL is unset and $ENV_FILE is not readable" >&2
    exit 2
  fi
  set -a
  . "$ENV_FILE"
  set +a
fi

umask 077
cd "$RCORD_HOME"
report="$(RUST_LOG=off "$RCORD_HOME/rcord-cli" admin backup | tail -n 1)"
directory="${report%% *}"
if [[ ! -f "$directory/manifest.json" || ! -f "$directory/rcord.db" ]]; then
  echo "backup did not produce a complete directory: $report" >&2
  exit 1
fi
echo "backup $report"

root="$(dirname "$directory")"
mapfile -t backups < <(find "$root" -mindepth 1 -maxdepth 1 -type d -name 'rcord-*' -printf '%f\n' | LC_ALL=C sort)
excess=$(( ${#backups[@]} - KEEP ))
for (( index = 0; index < excess; index++ )); do
  rm -rf -- "${root:?}/${backups[$index]}"
  echo "removed ${backups[$index]}"
done

if [[ -n "$COPY_TO" ]]; then
  mkdir -p -- "$COPY_TO"
  cp -a -- "$directory" "$COPY_TO/"
  echo "copied to $COPY_TO/$(basename "$directory")"
fi
