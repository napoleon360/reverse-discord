---
title: Centre de dépannage
nav: Dépannage
group: pages
order: 2
summary: Partez du symptôme. Chaque fiche donne la cause la plus probable, le remède et le guide concerné.
---

## Chercher par symptôme {#symptomes}

::widget troubleshooting

## Où lire les journaux

```bash
journalctl -u rcord-server -n 50
journalctl -u rcord-voice -n 50
journalctl -u nex-rcord -n 50
journalctl -u caddy -n 50
```

Sous Docker :

```bash
docker compose -f deploy/docker/docker-compose.yml logs server
```

## Vérifier que l’instance répond

```bash
curl -fsS {{origin}}/health
```

## Signaler un défaut

Si aucune fiche ne correspond, ouvrez un ticket sur le dépôt avec la version, le système, la ligne du journal et les étapes pour reproduire. Ne collez jamais `rcord.env`, un jeton ni un secret.
