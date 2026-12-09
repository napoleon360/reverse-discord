# Site de rcord

Le site officiel de rcord : vitrine, page de téléchargement, guides d’installation, référence des variables, sécurité, dépannage et FAQ.

C’est un site entièrement statique (SvelteKit avec `adapter-static`, Svelte 5, TypeScript). Il ne charge aucune ressource externe : polices, icônes et coloration du code sont dans le paquet. Il n’a aucun lien avec `apps/desktop/ui` et ne change pas son budget de build.

## Commandes

| Commande | Effet |
| --- | --- |
| `npm ci` | Installe les dépendances. |
| `npm run dev` | Serveur de développement. |
| `npm run build` | Construit le site dans `dist/`. |
| `npm run preview` | Sert `dist/` sur `http://127.0.0.1:4173`, comme GitHub Pages le ferait. |
| `npm run typecheck` | `tsc --noEmit`. |
| `npm run check` | `svelte-check`, zéro erreur et zéro avertissement attendus. |
| `npm test` | Tests de cohérence sur `dist/` : à lancer après `npm run build`. |
| `npm run scenario` | Scénario Chrome sans interface sur `dist/`. |

## Déployer en deux minutes

Le dossier à publier est toujours `apps/site/dist`.

### Cloudflare Pages

1. Créez un projet Pages relié au dépôt.
2. Répertoire racine : `apps/site`. Commande de build : `npm run build`. Répertoire de sortie : `dist`.
3. Laissez `SITE_BASE` vide : le site est servi à la racine du domaine.

### GitHub Pages

1. Dans Settings › Pages, choisissez la source « GitHub Actions ».
2. Lancez à la main le workflow « Deploy site » (`.github/workflows/deploy-site.yml`). Il ne se déclenche jamais seul.
3. Le chemin de base par défaut est `/reverse-discord/`, pour `https://paulmacur.github.io/reverse-discord/`. Passez `/` pour un domaine dédié.

GitHub Pages sur un dépôt privé demande une offre payante.

Pour construire à la main avec ce chemin de base :

```bash
SITE_BASE=/reverse-discord/ npm run build
```

Sous PowerShell : `$env:SITE_BASE = '/reverse-discord/'; npm run build`. Sous Git Bash pour Windows, préfixez la commande de `MSYS_NO_PATHCONV=1`, sinon le chemin est réécrit en chemin de disque et le build s’arrête.

### Caddy

1. Copiez `dist/` sur la machine, par exemple dans `/var/www/rcord-site`.
2. Partez de `deploy/caddy/Caddyfile.site` : il lit `SITE_DOMAIN` et `SITE_ROOT`.
3. Rechargez Caddy.

## Adresses directes

Chaque page est prérendue dans son propre fichier (`guides/nex-musique.html`, `download.html`). Une adresse ouverte ou rechargée directement répond donc 200 sur les trois hébergements, sans réécriture.

| Fichier | Rôle |
| --- | --- |
| `dist/404.html` | Page servie pour une adresse inconnue, avec le statut 404. |
| `dist/_redirects` | Règle de repli `/* /index.html 200`, pour les hébergeurs qui la lisent. Le site n’en dépend pas : chaque page a son fichier. |
| `dist/.nojekyll` | Empêche GitHub Pages d’ignorer le dossier `_app`. |

## Changer l’adresse du dépôt

Toutes les adresses GitHub (dépôt, versions, tickets, clonage) sont dans `src/lib/siteConfig.ts`, et nulle part ailleurs : un test le vérifie.

## Écrire un guide

Un guide est un fichier Markdown de `src/content/guides/`. Son nom doit aussi figurer dans `src/lib/slugs.ts`, sinon le build s’arrête.

| Écriture | Effet |
| --- | --- |
| `{{origin}}`, `{{host}}` | Remplacés en direct par l’adresse saisie dans la barre « Votre instance ». |
| `::env RCORD_A RCORD_B` | Tableau des variables citées, tiré de `src/content/env.ts`. |
| `::widget nom` | Composant interactif : générateur, référence, commandes de Nex. |
| `> [!NOTE] Titre` | Encadré. `WARNING` et `OK` existent aussi. |
| `## Titre {#ancre}` | Ancre choisie à la main. |

Le build s’arrête sur un lien interne cassé, une ancre absente, une variable inconnue de `env.ts` ou une langue de bloc de code non prévue.

## Ce que vérifient les tests

- Aucun lien interne ni aucune ancre cassés dans `dist/`.
- Chaque variable `RCORD_*` ou `NEX_*` citée existe dans le dépôt (`deploy/`, `crates/`, `tools/scripts/`, `bots/nex-rcord/`, `apps/desktop/src-tauri/src/`, `sdk/`).
- Chaque variable de `deploy/rcord.env.example` est dans la référence.
- Chaque commande slash citée existe dans le relevé des commandes de Nex.
- Aucune ressource externe, aucun attribut `style` en ligne, une CSP dans chaque page.
- Aucun emoji, aucun commentaire.

## Scénario Chrome

`npm run scenario` ouvre un seul Chrome sans interface sur `dist/` et vérifie les deux thèmes à 1440 × 900, 1280 × 720 et 390 × 844 : axe-core, débordement horizontal, violations de CSP, requêtes externes, erreurs de console, puis les interactions (démonstrateur, schéma, domaine en direct, recherche, calculateur, générateur, copie, thème, mouvement réduit, absence de JavaScript). Les captures vont dans `.captures/`, hors dépôt.

| Option | Effet |
| --- | --- |
| `--only matrix,interactions` | Ne joue que les étapes nommées. |
| `--quick` | Toutes les pages et les accès directs seulement. |
| `--port 4317` | Port du serveur d’aperçu. |

`CHROME_PATH` désigne l’exécutable de Chrome s’il n’est pas à son emplacement habituel.
