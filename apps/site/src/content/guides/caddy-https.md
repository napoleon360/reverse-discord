---
title: Caddy, HTTPS et proxy de confiance
nav: Caddy et HTTPS
group: installer
order: 5
summary: Le Caddyfile du dépôt adapté à votre domaine, le secret du proxy et ce qui reste hors HTTPS par conception.
---

rcord ne parle en clair qu’à sa propre machine. Tout le reste passe par Caddy, qui termine TLS 1.3 et transmet à `127.0.0.1:8080`. Le serveur ne croit les en-têtes `X-Forwarded-*` que d’un proxy déclaré qui présente le secret partagé.

## Prérequis

- Caddy installé (`sudo apt install caddy`).
- Un enregistrement A (et AAAA si l’IPv6 est routée) de `{{host}}` vers la machine.
- Le port 443 ouvert en TCP et en UDP (HTTP/3). Le port 80 peut rester fermé : Caddy obtient son certificat par TLS-ALPN-01 sur le 443.

## Étapes

1. Générez le secret du proxy et posez-le dans l’environnement de rcord.

```bash
openssl rand -hex 32
```

```env
RCORD_HTTP_BIND=127.0.0.1:8080
RCORD_PUBLIC_HOST={{host}}
RCORD_PUBLIC_URL={{origin}}
RCORD_ALLOWED_ORIGINS={{origin}}
RCORD_TRUSTED_PROXIES=127.0.0.1,::1
RCORD_PROXY_SECRET=<le secret tiré ci-dessus>
RCORD_UI_DIR=/opt/rcord/ui
```

2. Écrivez `/etc/caddy/Caddyfile`. Le fichier ci-dessous est celui du dépôt (`deploy/caddy/Caddyfile`), avec votre domaine à la place de ses variables.

```caddyfile
http://{{host}} {
	redir https://{host}{uri} 308
}

https://{{host}} {
	tls {
		protocols tls1.3
	}
	encode zstd gzip
	header {
		Strict-Transport-Security "max-age=31536000"
		X-Content-Type-Options "nosniff"
		Referrer-Policy "no-referrer"
		?X-Frame-Options "DENY"
		?Permissions-Policy "accelerometer=(), browsing-topics=(), camera=(self), display-capture=(self), geolocation=(), gyroscope=(), hid=(), idle-detection=(), magnetometer=(), microphone=(self), midi=(), payment=(), serial=(), usb=(), xr-spatial-tracking=()"
		Cross-Origin-Opener-Policy "same-origin"
		-Server
	}
	@metrics path /metrics /metrics/*
	handle @metrics {
		respond 404
	}
	@backend path /api/* /gateway /health /plugin-sandbox
	handle @backend {
		reverse_proxy 127.0.0.1:8080 {
			header_up x-rcord-proxy-secret <RCORD_PROXY_SECRET>
		}
	}
	@pwa path /sw.js /manifest.webmanifest
	header @pwa Cache-Control "no-cache"
	@manifest path /manifest.webmanifest
	header @manifest >Content-Type "application/manifest+json"
	@cosmetics path /assets/cosmetics/*
	header @cosmetics Cache-Control "public, max-age=86400"
	@sounds path /assets/sounds/*
	header @sounds Cache-Control "public, max-age=86400"
	@soundwebm path /assets/sounds/*.webm
	header @soundwebm >Content-Type "audio/webm"
	@soundm4a path /assets/sounds/*.m4a
	header @soundm4a >Content-Type "audio/mp4"
	handle {
		root * /opt/rcord/ui
		header ?Content-Security-Policy "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:; connect-src 'self'; font-src 'self'; manifest-src 'self'; worker-src 'self'; frame-src https://www.youtube-nocookie.com 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'"
		@invite path /invite/*
		rewrite @invite /index.html
		@asset {
			file {path}
			not path / /index.html
		}
		handle @asset {
			file_server
		}
		handle {
			reverse_proxy 127.0.0.1:8080 {
				header_up x-rcord-proxy-secret <RCORD_PROXY_SECRET>
				@unserved status 404
				handle_response @unserved {
					rewrite * /index.html
					file_server
				}
			}
		}
	}
}
```

3. Protégez le fichier (il contient le secret), validez et rechargez.

```bash
sudo chown root:caddy /etc/caddy/Caddyfile
sudo chmod 0640 /etc/caddy/Caddyfile
sudo caddy validate --config /etc/caddy/Caddyfile
sudo systemctl reload caddy
```

## Ce que fait ce fichier

- TLS 1.3 seulement, certificat Let’s Encrypt automatique, HTTP/3, compression zstd et gzip.
- `/metrics` répond toujours 404 au public.
- `/api/*`, `/gateway` et `/health` vont à `rcord-server`.
- Les fichiers statiques de l’interface sont servis par Caddy ; les documents de l’interface sont transmis à `rcord-server`, qui pose la CSP à jour (origines des applications embarquées approuvées). Si le serveur répond 404 faute de `RCORD_UI_DIR`, Caddy sert `index.html` avec sa CSP statique.
- `img-src` n’admet aucun site tiers : les aperçus de liens sont téléchargés et ré-encodés par le serveur.

## Variables .env exactes

::env RCORD_HTTP_BIND RCORD_PUBLIC_HOST RCORD_PUBLIC_URL RCORD_ALLOWED_ORIGINS RCORD_TRUSTED_PROXIES RCORD_PROXY_SECRET RCORD_UI_DIR

## Vérification

```bash
curl -sI {{origin}}/health
curl -sI {{origin}}/ | grep -i content-security-policy
curl -s -o /dev/null -w "%{http_code}\n" {{origin}}/metrics
```

La première commande répond 200, la deuxième affiche la CSP avec `frame-src https://www.youtube-nocookie.com`, la troisième affiche `404`.

## Ce qui reste hors HTTPS, par conception

- Le média du SFU : UDP sur le port 50000, chiffré par DTLS-SRTP.
- Le canal de contrôle serveur ↔ SFU (`127.0.0.1:50001`) : signé par HMAC, non chiffré, à garder sur la boucle locale.
- Le tronçon Caddy → `rcord-server` sur `127.0.0.1:8080`.
- Le port 80, si vous l’ouvrez : Caddy n’y fait que rediriger vers HTTPS.

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| 403 `{"code":40030}` | La requête arrive en clair d’une autre machine, ou le proxy n’est pas dans `RCORD_TRUSTED_PROXIES`, ou il n’envoie pas le bon secret. |
| Tout le monde est limité en même temps (429), journal `X-Forwarded-For and X-Forwarded-Proto were ignored` | Le secret de `header_up` diffère de `RCORD_PROXY_SECRET` : tous les clients partagent alors l’adresse du proxy. |
| Le serveur refuse de démarrer après l’ajout d’une origine | `RCORD_ALLOWED_ORIGINS` contient une origine `http://` autre que `localhost` ou `127.0.0.1`. |
| Le gateway répond 403 | L’en-tête `Origin` ne correspond ni à `Host` ni à `RCORD_ALLOWED_ORIGINS`. |
