#!/usr/bin/env bash
set -euo pipefail

SOURCE="$(cd "$(dirname "$0")" && pwd)"
FIREWALL="${1:-}"
ENV_FILE=/etc/rcord/rcord.env

if [[ "$(id -u)" -ne 0 ]]; then
  echo "install-pi.sh must run as root" >&2
  exit 1
fi
for needed in bin/rcord-server bin/rcord-voice bin/rcord-cli bin/backup.sh bin/restore.sh ui/index.html Caddyfile rcord.env.example ufw-rules.sh 99-rcord.conf; do
  if [[ ! -e "$SOURCE/$needed" ]]; then
    echo "missing $SOURCE/$needed" >&2
    exit 1
  fi
done

id -u rcord >/dev/null 2>&1 || useradd --system --home-dir /opt/rcord --shell /usr/sbin/nologin rcord
install -d -o root -g root -m 0755 /opt/rcord
install -d -o root -g root -m 0700 /etc/rcord

if [[ ! -f "$ENV_FILE" ]]; then
  install -o root -g root -m 0600 "$SOURCE/rcord.env.example" "$ENV_FILE"
  voice_secret="$(head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n')"
  url_secret="$(head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n')"
  sed -i "s/^RCORD_VOICE_TOKEN_SECRET=.*/RCORD_VOICE_TOKEN_SECRET=${voice_secret}/; s/^RCORD_ATTACHMENT_URL_SECRET=.*/RCORD_ATTACHMENT_URL_SECRET=${url_secret}/" "$ENV_FILE"
  echo "created $ENV_FILE with fresh secrets"
  echo "set RCORD_PUBLIC_HOST, RCORD_ALLOWED_ORIGINS and RCORD_VOICE_PUBLIC_ADDR in it, then run install-pi.sh again"
  exit 0
fi
chown root:root "$ENV_FILE"
chmod 0600 "$ENV_FILE"
domain="$(sed -n 's/^RCORD_PUBLIC_HOST=//p' "$ENV_FILE" | tail -n 1)"
if [[ -z "$domain" || "$domain" == "chat.example.org" || "$domain" == "127.0.0.1" ]]; then
  echo "set RCORD_PUBLIC_HOST to the public domain name in $ENV_FILE" >&2
  exit 1
fi
if ! [[ "$domain" =~ ^[A-Za-z0-9.-]+$ ]]; then
  echo "RCORD_PUBLIC_HOST must be a bare domain name, got $domain" >&2
  exit 1
fi

install -o root -g root -m 0755 "$SOURCE"/bin/rcord-server "$SOURCE"/bin/rcord-voice "$SOURCE"/bin/rcord-cli /opt/rcord/
install -o root -g root -m 0755 "$SOURCE"/bin/backup.sh "$SOURCE"/bin/restore.sh /opt/rcord/
rm -rf /opt/rcord/ui.new
cp -r "$SOURCE/ui" /opt/rcord/ui.new
chown -R root:root /opt/rcord/ui.new
find /opt/rcord/ui.new -type d -exec chmod 0755 {} +
find /opt/rcord/ui.new -type f -exec chmod 0644 {} +
rm -rf /opt/rcord/ui
mv /opt/rcord/ui.new /opt/rcord/ui

install -o root -g root -m 0644 "$SOURCE"/systemd/*.service "$SOURCE"/systemd/*.timer /etc/systemd/system/
install -o root -g root -m 0644 "$SOURCE/99-rcord.conf" /etc/sysctl.d/99-rcord.conf
sysctl --system >/dev/null

if command -v caddy >/dev/null 2>&1; then
  install -d -o root -g root -m 0755 /etc/caddy
  sed "s|{\$RCORD_DOMAIN:localhost}|${domain}|" "$SOURCE/Caddyfile" > /etc/caddy/Caddyfile
  chmod 0644 /etc/caddy/Caddyfile
  caddy validate --config /etc/caddy/Caddyfile --adapter caddyfile
  systemctl enable caddy
  systemctl reload caddy || systemctl restart caddy
else
  echo "caddy is not installed: apt install caddy, then run install-pi.sh again" >&2
  exit 1
fi

if [[ "$FIREWALL" == "--firewall" ]]; then
  bash "$SOURCE/ufw-rules.sh"
fi

systemctl daemon-reload
systemctl enable rcord-server.service rcord-voice.service rcord-backup.timer
systemctl restart rcord-voice.service rcord-server.service
systemctl start rcord-backup.timer
systemctl --no-pager --lines=0 status rcord-server.service rcord-voice.service rcord-backup.timer
