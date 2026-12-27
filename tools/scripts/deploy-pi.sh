#!/usr/bin/env bash
set -euo pipefail

HOST="${1:?usage: deploy-pi.sh user@pi [--firewall] [--voice-account]}"
shift
OPTIONS=""
for option in "$@"; do
  case "$option" in
    "") ;;
    --firewall | --voice-account) OPTIONS="$OPTIONS $option" ;;
    *)
      echo "usage: deploy-pi.sh user@pi [--firewall] [--voice-account]" >&2
      exit 2
      ;;
  esac
done
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
TARGET="$ROOT/target/aarch64-unknown-linux-gnu/release"
STAGE="$(mktemp -d)"
trap 'rm -rf -- "$STAGE"' EXIT

cd "$ROOT"
cross build --release --target aarch64-unknown-linux-gnu -p rcord-server -p rcord-voice -p rcord-cli
(cd "$ROOT/apps/desktop/ui" && npm ci --no-audit --no-fund && npx vite build)

mkdir -p "$STAGE/bin" "$STAGE/ui" "$STAGE/systemd"
cp "$TARGET/rcord-server" "$TARGET/rcord-voice" "$TARGET/rcord-cli" "$STAGE/bin/"
cp "$ROOT/tools/scripts/backup.sh" "$ROOT/tools/scripts/restore.sh" "$ROOT/deploy/voice-env.sh" "$STAGE/bin/"
cp -r "$ROOT/apps/desktop/ui/dist/." "$STAGE/ui/"
cp "$ROOT"/deploy/systemd/*.service "$ROOT"/deploy/systemd/*.timer "$ROOT"/deploy/systemd/*.conf "$STAGE/systemd/"
cp "$ROOT/deploy/caddy/Caddyfile" "$ROOT/deploy/rcord.env.example" "$ROOT/deploy/ufw-rules.sh" \
  "$ROOT/deploy/install-pi.sh" "$ROOT/deploy/sysctl/99-rcord.conf" "$STAGE/"
mkdir -p "$STAGE/nex"
cp -r "$ROOT/bots/nex-rcord/nex_rcord" "$ROOT/sdk/python/rcord_bot" "$STAGE/nex/"
cp "$ROOT/bots/nex-rcord/pyproject.toml" "$ROOT/bots/nex-rcord/deploy/nex-rcord.service" "$STAGE/nex/"
cp "$ROOT/bots/nex-rcord/.env.example" "$STAGE/nex/nex.env.example"
find "$STAGE/nex" -type d -name '__pycache__' -prune -exec rm -rf -- {} +
find "$STAGE" -type f \( -name '*.sh' -o -name '*.service' -o -name '*.timer' -o -name 'Caddyfile' \
  -o -name '*.conf' -o -name '*.example' \) -exec sed -i 's/\r$//' {} +
find "$STAGE/nex" -type f \( -name '*.toml' -o -name '*.py' -o -name '*.json' \) -exec sed -i 's/\r$//' {} +

ssh "$HOST" 'rm -rf /tmp/rcord-deploy && mkdir -m 0700 /tmp/rcord-deploy'
scp -r "$STAGE/." "$HOST:/tmp/rcord-deploy/"
ssh -t "$HOST" "sudo bash /tmp/rcord-deploy/install-pi.sh$OPTIONS; status=\$?; rm -rf /tmp/rcord-deploy; exit \$status"
