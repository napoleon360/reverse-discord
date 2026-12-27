#!/usr/bin/env bash
set -euo pipefail

SOURCE="$(cd "$(dirname "$0")" && pwd)"
FIREWALL=""
VOICE_ACCOUNT=""
for option in "$@"; do
  case "$option" in
    "") ;;
    --firewall) FIREWALL="$option" ;;
    --voice-account) VOICE_ACCOUNT="$option" ;;
    *)
      echo "usage: install-pi.sh [--firewall] [--voice-account]" >&2
      exit 2
      ;;
  esac
done
ENV_FILE=/etc/rcord/rcord.env
VOICE_UNIT=/etc/systemd/system/rcord-voice.service
VOICE_DROPIN=/etc/systemd/system/rcord-voice.service.d/account.conf
TLS_DIR=/etc/caddy/tls
NEX_HOME=/opt/nex-rcord
NEX_VENV=/opt/nex-rcord/venv
NEX_ENV=/etc/nex-rcord/nex.env
NEX_PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin

if [[ "$(id -u)" -ne 0 ]]; then
  echo "install-pi.sh must run as root" >&2
  exit 1
fi
for needed in bin/rcord-server bin/rcord-voice bin/rcord-cli bin/backup.sh bin/restore.sh bin/voice-env.sh ui/index.html Caddyfile rcord.env.example ufw-rules.sh 99-rcord.conf systemd/rcord-tailscale-cert.service systemd/rcord-tailscale-cert.timer systemd/rcord-voice-account.conf; do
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

nex_setting() {
  if [[ -f "$NEX_ENV" ]]; then
    sed -n "s/^$1=//p" "$NEX_ENV" | tail -n 1
  fi
}

nex_has() {
  "$NEX_VENV/bin/python" -c "import importlib.util, sys; sys.exit(0 if all(importlib.util.find_spec(name) for name in sys.argv[1:]) else 1)" "$@" >/dev/null 2>&1
}

install_nex() (
  umask 022
  source="$SOURCE/nex"
  if [[ "$(systemctl is-enabled nex-rcord.service 2>/dev/null || true)" == "masked" ]]; then
    echo "nex-rcord.service is masked: Nex is left untouched"
    return 0
  fi
  for needed in nex_rcord/__main__.py rcord_bot/__init__.py pyproject.toml nex-rcord.service nex.env.example; do
    if [[ ! -e "$source/$needed" ]]; then
      echo "missing $source/$needed" >&2
      return 1
    fi
  done
  if ! python3 -c 'import ensurepip, sys, venv; sys.exit(0 if sys.version_info >= (3, 11) else 1)' >/dev/null 2>&1; then
    echo "Nex needs Python 3.11 or newer with its venv module: apt install python3-venv, then run install-pi.sh again" >&2
    return 1
  fi
  id -u nex >/dev/null 2>&1 || useradd --system --home-dir "$NEX_HOME" --shell /usr/sbin/nologin nex || return 1
  install -d -o root -g root -m 0755 "$NEX_HOME" || return 1
  install -d -o root -g root -m 0700 /etc/nex-rcord || return 1
  if ! "$NEX_VENV/bin/python" -c 'import sys; sys.exit(0 if sys.version_info >= (3, 11) else 1)' >/dev/null 2>&1; then
    echo "creating the Python environment of Nex in $NEX_VENV"
    python3 -m venv --clear "$NEX_VENV" || return 1
  fi
  wanted="$(sha256sum "$source/pyproject.toml" | cut -d' ' -f1)"
  current="$(cat "$NEX_VENV/nex-deps.sha256" 2>/dev/null || true)"
  if [[ "$current" != "$wanted" ]] || ! nex_has yt_dlp PIL tzdata; then
    mapfile -t requirements < <("$NEX_VENV/bin/python" -c "import sys, tomllib; print('\n'.join(tomllib.load(open(sys.argv[1], 'rb'))['project']['dependencies']))" "$source/pyproject.toml")
    if [[ "${#requirements[@]}" -eq 0 ]]; then
      echo "the dependency list of $source/pyproject.toml cannot be read" >&2
      return 1
    fi
    echo "installing the dependencies of Nex: ${requirements[*]}"
    if "$NEX_VENV/bin/python" -m pip install --disable-pip-version-check --quiet --upgrade "${requirements[@]}"; then
      echo "$wanted" > "$NEX_VENV/nex-deps.sha256"
    elif nex_has yt_dlp PIL tzdata; then
      echo "warning: the dependencies of Nex could not be updated (is the Pi offline?): the installed versions are kept and the next install-pi.sh tries again" >&2
    else
      echo "the dependencies of Nex could not be installed: check the network of the Pi, then run install-pi.sh again" >&2
      return 1
    fi
  fi
  for package in nex_rcord rcord_bot; do
    rm -rf "$NEX_HOME/$package.new"
    cp -r "$source/$package" "$NEX_HOME/$package.new" || return 1
    chown -R root:root "$NEX_HOME/$package.new" || return 1
    find "$NEX_HOME/$package.new" -type d -exec chmod 0755 {} + || return 1
    find "$NEX_HOME/$package.new" -type f -exec chmod 0644 {} + || return 1
    rm -rf "$NEX_HOME/$package"
    mv "$NEX_HOME/$package.new" "$NEX_HOME/$package" || return 1
  done
  if [[ ! -f "$NEX_ENV" ]]; then
    install -o root -g root -m 0600 "$source/nex.env.example" "$NEX_ENV" || return 1
    bind="$(setting RCORD_HTTP_BIND)"
    port="${bind##*:}"
    if ! [[ "$port" =~ ^[0-9]+$ ]]; then
      port=8080
    fi
    sed -i "s|^NEX_INSTANCE_URL=.*|NEX_INSTANCE_URL=http://127.0.0.1:${port}|" "$NEX_ENV" || return 1
    echo "created $NEX_ENV: Nex reaches rcord-server on http://127.0.0.1:${port}, NEX_TOKEN stays empty because systemd hands the official token to the unit"
  else
    chown root:root "$NEX_ENV" || return 1
    chmod 0600 "$NEX_ENV" || return 1
  fi
  install -o root -g root -m 0644 "$source/nex-rcord.service" /etc/systemd/system/nex-rcord.service || return 1
  systemctl daemon-reload || return 1
  systemctl enable nex-rcord.service >/dev/null 2>&1 || return 1
  if ! command -v ffmpeg >/dev/null 2>&1 && [[ -z "$(nex_setting NEX_FFMPEG)" ]]; then
    echo "warning: ffmpeg is not installed: /music play, the volume and the filters stay unavailable until apt install ffmpeg" >&2
  fi
  js="$(nex_setting NEX_YTDLP_JS)"
  echo "tools of Nex, as nex-rcord.service sees them:"
  if ! (cd "$NEX_HOME" && runuser -u nex -- env -i PATH="$NEX_PATH" PYTHONDONTWRITEBYTECODE=1 NEX_YTDLP_JS="${js:-aucun}" \
    NEX_FFMPEG="$(nex_setting NEX_FFMPEG)" NEX_YTDLP="$(nex_setting NEX_YTDLP)" "$NEX_VENV/bin/python" -m nex_rcord doctor | sed 's/^/  /'); then
    echo "warning: the tool check of Nex failed: journalctl -u nex-rcord tells whether Nex starts" >&2
  fi
  echo "Nex is installed in $NEX_HOME and follows rcord-server.service (journalctl -u nex-rcord -f)"
)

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
install -o root -g root -m 0755 "$SOURCE"/bin/backup.sh "$SOURCE"/bin/restore.sh "$SOURCE"/bin/voice-env.sh /opt/rcord/
rm -rf /opt/rcord/ui.new
cp -r "$SOURCE/ui" /opt/rcord/ui.new
chown -R root:root /opt/rcord/ui.new
find /opt/rcord/ui.new -type d -exec chmod 0755 {} +
find /opt/rcord/ui.new -type f -exec chmod 0644 {} +
rm -rf /opt/rcord/ui
mv /opt/rcord/ui.new /opt/rcord/ui

if [[ -n "$VOICE_ACCOUNT" || -e "$VOICE_DROPIN" || ! -e "$VOICE_UNIT" ]]; then
  id -u rcord-voice >/dev/null 2>&1 || useradd --system --home-dir /opt/rcord --shell /usr/sbin/nologin rcord-voice
  /opt/rcord/voice-env.sh
  install -d -o root -g root -m 0755 "$(dirname "$VOICE_DROPIN")"
  install -o root -g root -m 0644 "$SOURCE/systemd/rcord-voice-account.conf" "$VOICE_DROPIN"
  echo "the voice relay runs as rcord-voice and reads only its own settings, copied from $ENV_FILE at each start"
else
  echo "the voice relay keeps the account and the settings file of the server, as before; --voice-account gives it its own (optional, docs/deploy-raspberry-pi.md)"
fi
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

if [[ -d "$SOURCE/nex" ]]; then
  if ! install_nex; then
    echo "warning: Nex, the official bot, was not installed or updated (see above); rcord itself is installed and starts without it" >&2
  fi
else
  echo "no nex directory next to install-pi.sh: Nex is left untouched"
fi

stockfish_binary() {
  local configured candidate
  configured="$(setting RCORD_STOCKFISH_PATH)"
  if [[ -n "$configured" ]]; then
    [[ -x "$configured" ]] && echo "$configured"
    return 0
  fi
  for candidate in "$(command -v stockfish 2>/dev/null)" /usr/games/stockfish /usr/local/bin/stockfish; do
    if [[ -n "$candidate" && -x "$candidate" ]]; then
      echo "$candidate"
      return 0
    fi
  done
}

if [[ -z "$(stockfish_binary)" && -z "$(setting RCORD_STOCKFISH_PATH)" ]] && command -v apt-get >/dev/null 2>&1; then
  if ! DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends stockfish >/dev/null 2>&1; then
    echo "warning: apt-get could not install stockfish now: run apt update then apt install stockfish when the network is up" >&2
  fi
fi
if [[ -n "$(stockfish_binary)" ]]; then
  echo "stockfish found at $(stockfish_binary): the chess bots from 1350 to 2400 Elo are available"
elif [[ -n "$(setting RCORD_STOCKFISH_PATH)" ]]; then
  echo "warning: RCORD_STOCKFISH_PATH in $ENV_FILE does not name an executable file: the chess bots from 1350 to 2400 Elo stay disabled" >&2
else
  echo "warning: stockfish is not installed: the chess bots from 1350 to 2400 Elo stay disabled until apt install stockfish; the 400 and 800 Elo bots and the Connect Four bots work without it" >&2
fi

systemctl enable rcord-server.service rcord-voice.service rcord-backup.timer
systemctl restart rcord-voice.service rcord-server.service
systemctl start rcord-backup.timer
systemctl --no-pager --lines=0 status rcord-server.service rcord-voice.service rcord-backup.timer
