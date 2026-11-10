# Déploiement Raspberry Pi 4

Système : Raspberry Pi OS Lite 64 bits, Ethernet, alimentation 5 V 3 A, dissipateur + ventilateur.

1. Créer l’utilisateur `rcord` et `/opt/rcord`.
2. Copier `.env` (jamais le dépôt) et les binaires `rcord-server` / `rcord-voice`.
3. Installer Caddy pour TLS (Let’s Encrypt) ; le backend écoute en HTTP local.
4. `sudo cp deploy/sysctl/99-rcord.conf /etc/sysctl.d/` puis `sysctl --system`.
5. `sudo cp deploy/systemd/*.service /etc/systemd/system/`
6. `sudo systemctl enable --now rcord-server rcord-voice caddy`
7. Pare-feu : TCP 443 et UDP 50000 uniquement (SSH par clé).

Compilation depuis le PC :

```bash
./tools/scripts/cross-build.sh
./tools/scripts/deploy-pi.sh pi@<ip>
```
