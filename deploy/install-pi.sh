#!/usr/bin/env bash
set -euo pipefail

SOURCE="$(cd "$(dirname "$0")" && pwd)"
FIREWALL="${1:-}"
ENV_FILE=/etc/rcord/rcord.env
TLS_DIR=/etc/caddy/tls

if [[ "$(id -u)" -ne 0 ]]; then
  echo "install-pi.sh must run as root" >&2
  exit 1
fi
for needed in bin/rcord-server bin/rcord-voice bin/rcord-cli bin/backup.sh bin/restore.sh ui/index.html Caddyfile rcord.env.example ufw-rules.sh 99-rcord.conf systemd/rcord-tailscale-cert.service systemd/rcord-tailscale-cert.timer; do
  if [[ ! -e "$SOURCE/$needed" ]]; then
    echo "missing $SOURCE/$needed" >&2
    exit 1
  fi
done

fresh_secret() {
  head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n'
}

setting() {
  sed -n "s/^$1=//p" "$ENV_FILE" | tail -n 1
}

fill_secret() {
  local name="$1"
  if grep -q "^${name}=" "$ENV_FILE"; then
    if [[ -z "$(setting "$name")" ]]; then
      sed -i "s/^${name}=.*/${name}=$(fresh_secret)/" "$ENV_FILE"
      echo "generated $name in $ENV_FILE"
    fi
  else
    echo "${name}=$(fresh_secret)" >> "$ENV_FILE"
    echo "added $name to $ENV_FILE"
  fi
}

id -u rcord >/dev/null 2>&1 || useradd --system --home-dir /opt/rcord --shell /usr/sbin/nologin rcord
install -d -o root -g root -m 0755 /opt/rcord
install -d -o root -g root -m 0700 /etc/rcord

if [[ ! -f "$ENV_FILE" ]]; then
  install -o root -g root -m 0600 "$SOURCE/rcord.env.example" "$ENV_FILE"
  for name in RCORD_VOICE_TOKEN_SECRET RCORD_ATTACHMENT_URL_SECRET RCORD_TOTP_SECRET RCORD_METRICS_TOKEN RCORD_PROXY_SECRET RCORD_OAUTH_ENC_KEY; do
    fill_secret "$name"
  done
  echo "created $ENV_FILE with fresh secrets"
  echo "set RCORD_TLS_MODE, RCORD_PUBLIC_HOST, RCORD_ALLOWED_ORIGINS and RCORD_VOICE_PUBLIC_ADDR in it, then run install-pi.sh again"
  exit 0
fi
chown root:root "$ENV_FILE"
chmod 0600 "$ENV_FILE"
for name in RCORD_TOTP_SECRET RCORD_METRICS_TOKEN RCORD_PROXY_SECRET RCORD_OAUTH_ENC_KEY; do
  fill_secret "$name"
done

if [[ -z "$(setting RCORD_ADMIN_ALLOWLIST)" ]]; then
  echo "warning: RCORD_ADMIN_ALLOWLIST is empty in $ENV_FILE; once your account is promoted with rcord-cli admin promote, put its numeric ID there and restart rcord-server" >&2
fi
if [[ "$(setting RCORD_REGISTRATION_MODE)" != "invite_only" && "$(setting RCORD_REGISTRATION_MODE)" != "closed" ]]; then
  echo "warning: RCORD_REGISTRATION_MODE is not invite_only in $ENV_FILE, so anyone reaching the instance can create an account" >&2
fi

mode="$(setting RCORD_TLS_MODE)"
mode="${mode:-acme}"
if [[ "$mode" != "acme" && "$mode" != "tailscale" ]]; then
  echo "RCORD_TLS_MODE must be acme or tailscale, got $mode" >&2
  exit 1
fi
domain="$(setting RCORD_PUBLIC_HOST)"
if [[ -z "$domain" || "$domain" == "chat.example.org" || "$domain" == "127.0.0.1" ]]; then
  echo "set RCORD_PUBLIC_HOST to the HTTPS host name in $ENV_FILE" >&2
  exit 1
fi
if ! [[ "$domain" =~ ^[A-Za-z0-9.-]+$ ]]; then
  echo "RCORD_PUBLIC_HOST must be a bare host name, got $domain" >&2
  exit 1
fi
if [[ "$mode" == "tailscale" && ! "$domain" =~ \.ts\.net$ ]]; then
  echo "RCORD_TLS_MODE=tailscale needs the MagicDNS name of the Pi (pi.your-tailnet.ts.net) in RCORD_PUBLIC_HOST, got $domain" >&2
  exit 1
fi
origins="$(setting RCORD_ALLOWED_ORIGINS)"
if [[ -n "$origins" && "$origins" != *"https://$domain"* ]]; then
  echo "RCORD_ALLOWED_ORIGINS should list https://$domain, got $origins" >&2
  exit 1
fi
IFS=',' read -r -a listed <<< "$origins"
for origin in "${listed[@]}"; do
  origin="${origin// /}"
  if [[ "$origin" == http://* && ! "$origin" =~ ^http://(localhost|127\.0\.0\.1)(:[0-9]+)?$ ]]; then
    echo "RCORD_ALLOWED_ORIGINS may not list $origin: only https:// origins are accepted" >&2
    exit 1
  fi
done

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
systemctl daemon-reload

if ! command -v caddy >/dev/null 2>&1; then
  echo "caddy is not installed: apt install caddy, then run install-pi.sh again" >&2
  exit 1
fi
install -d -o root -g root -m 0755 /etc/caddy
if [[ "$mode" == "tailscale" ]]; then
  for tool in tailscale openssl; do
    if ! command -v "$tool" >/dev/null 2>&1; then
      echo "$tool is not installed on this Pi" >&2
      exit 1
    fi
  done
  install -d -o root -g caddy -m 0750 "$TLS_DIR"
  if ! systemctl start rcord-tailscale-cert.service; then
    if [[ ! -s "$TLS_DIR/rcord.crt" || ! -s "$TLS_DIR/rcord.key" ]]; then
      echo "the Tailscale certificate could not be obtained: journalctl -u rcord-tailscale-cert" >&2
      exit 1
    fi
    echo "the Tailscale certificate was not renewed now, the current one is kept: journalctl -u rcord-tailscale-cert" >&2
  fi
  systemctl enable --now rcord-tailscale-cert.timer
else
  systemctl disable --now rcord-tailscale-cert.timer >/dev/null 2>&1 || true
fi
proxy_secret="$(setting RCORD_PROXY_SECRET)"
if [[ ! "$proxy_secret" =~ ^[0-9a-f]{64}$ ]]; then
  echo "RCORD_PROXY_SECRET in $ENV_FILE must be 64 hexadecimal characters (empty it to get a fresh one)" >&2
  exit 1
fi
install -o root -g caddy -m 0640 /dev/null /etc/caddy/Caddyfile
sed -e "s|{\$RCORD_DOMAIN:localhost}|${domain}|" -e "s|{\$RCORD_TLS_MODE:acme}|${mode}|" \
  -e "s|{\$RCORD_PROXY_SECRET}|${proxy_secret}|" \
  "$SOURCE/Caddyfile" > /etc/caddy/Caddyfile
caddy validate --config /etc/caddy/Caddyfile --adapter caddyfile
systemctl enable caddy
systemctl reload caddy || systemctl restart caddy

if [[ "$FIREWALL" == "--firewall" ]]; then
  bash "$SOURCE/ufw-rules.sh"
fi

systemctl enable rcord-server.service rcord-voice.service rcord-backup.timer
systemctl restart rcord-voice.service rcord-server.service
systemctl start rcord-backup.timer
systemctl --no-pager --lines=0 status rcord-server.service rcord-voice.service rcord-backup.timer
