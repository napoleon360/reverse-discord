# Parité Discord — Popout de membre, profil complet, personnalisation du profil et éditeur d’avatar (J55-HS-b)

Fiche de référence construite avant le code. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`). Quand la documentation de Discord contredit la consigne du jalon, la consigne l’emporte et la ligne est marquée « adapté à rcord ».

## Sources consultées

Lues en entier :

- `https://docs.discord.com/developers/resources/guild` (rôles d’un membre : `PUT`/`DELETE /guilds/{id}/members/{id}/roles/{id}`, `MANAGE_ROLES`, réponse 204, événement Guild Member Update, `avatar_decoration_data` du membre, `PATCH /guilds/{id}/members/@me`).
- `https://docs.discord.com/developers/topics/permissions` (hiérarchie des rôles, `MANAGE_ROLES`).
- `https://docs.discord.com/developers/resources/user` (`accent_color`, `avatar_decoration_data`, `collectibles.nameplate` et sa `palette`).
- `https://docs.discord.com/developers/reference` (formats d’image, préfixe `a_` des images animées, tailles en puissance de deux).
- `https://discord.com/blog/how-to-customize-your-discord-profile`, `https://discord.com/blog/avatar-decorations-collect-and-keep-the-newest-styles`, `https://discord.com/blog/nameplates-land-in-the-shop`, `https://discord.com/blog/adding-the-discord-updates-you-want-to-see`, `https://discord.com/blog/introducing-profile-frames-decorative-borders-to-make-your-discord-profile-museum-worthy`.
- Notes de version : `https://discord.com/blog/discord-patch-notes-december-5-2024`, `https://discord.com/blog/discord-patch-notes-august-4-2026`, `https://discord.com/blog/discord-update-august-11-2026-changelog`, `https://discord.com/blog/improving-app-accessibility-a11y-updates`.

Vues seulement par les extraits de recherche (lecture directe refusée en 403) :

- `support.discord.com` : Custom Profiles (4403147417623), Per-Server Profiles (4409388345495), Avatar Decorations FAQ (13410113109911), Profile Effects (17828465914263), Nameplates (30408457944215), Profile Frames FAQ (40775065582615), Reduced Motion Setting (360040613412), Accessibility Settings Tab (1500010454681), Discord Roles and Permissions (214836687), Ignore (28084948873623), Block (217916488), Copy ID (206346498), Profile Privacy (38859942749463), Wishlist FAQ (36288192746903), Profile Widgets FAQ (35344672307607), Shop FAQ (17162747936663).
- Notes de version d’avril, mai, juillet et septembre 2026 du blog Discord.

Sources secondaires, jamais seules pour une ligne marquée « identique » : guide de l’université Drexel (profils et MP), demandes de fusion de clients tiers (`yapfast/yapfast#102`, `Dasemu/Ferrocord#47`), `zapier.com/blog/discord-roles`, fils de la communauté `support.discord.com/hc/*/community/posts/…`.

## 1. Popout de membre (mini-profil)

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 1.1 | Clic sur un membre de la liste de droite : popout ancré à la ligne | `MemberPopout` ancré au rectangle de la ligne cliquée (clavier compris), placement qui évite les débordements sur les quatre côtés | identique |
| 1.2 | Clic sur l’avatar ou le nom d’un auteur dans le chat | même popout, ancré à l’avatar ou au nom | identique |
| 1.3 | Clic sur une mention | même popout depuis la mention | identique |
| 1.4 | Clic sur un participant d’un salon vocal | même popout depuis la ligne du participant | adapté à rcord : comportement non confirmé par une source officielle, retenu pour la cohérence des points d’entrée |
| 1.5 | Clic droit sur un membre : menu contextuel avec « Profil » | menu contextuel existant ; « Profil » ouvre le profil complet | identique |
| 1.6 | Bannière en tête : image, couleur unie ou dégradé deux tons du thème | bannière image, sinon dégradé du thème, sinon couleur d’accent | identique |
| 1.7 | Boutons d’action rapide sur la bannière : ami, appel, menu « … » | boutons ronds « Ajouter en ami » (ou état de la relation), « Appel vocal », « … » | identique |
| 1.8 | Menu « … » : Voir le profil complet, Copier l’ID (mode développeur), Ignorer, Bloquer (avec confirmation) | mêmes entrées, « Copier l’identifiant » avec le mode développeur, plus les actions de modération permises (exclusion temporaire, expulsion, bannissement) et le signalement | adapté à rcord : la modération y est regroupée pour éviter un second menu |
| 1.9 | Avatar 80 px rond, chevauchant la bannière, pastille de statut | identique, décoration superposée sans capter les clics | identique |
| 1.10 | Clic sur l’avatar du popout | voile « Voir le profil » au survol, ouvre le profil complet | adapté à rcord : Discord 2026 ouvre l’image en plein écran ; la consigne du jalon demande le profil complet |
| 1.11 | Nom d’affichage (pseudo de serveur s’il existe), `@identifiant`, badges avec infobulles | identique, badges `<RcordBadge>` de J55-HS-a | identique |
| 1.12 | Amis et serveurs en commun | mini-avatars empilés et compteurs ; chacun ouvre l’onglet correspondant du profil complet | identique |
| 1.13 | Statut personnalisé et bio, sans coupure silencieuse | statut et bio tronqués proprement (ellipse et « Voir plus » vers le profil complet) | identique |
| 1.14 | Section « Rôles » : pastilles colorées, « + » pour ajouter, retrait par pastille | pastilles avec point de couleur ; `×` et `+` (menu de recherche) seulement si l’auteur peut gérer ce rôle (voir 2.x) | identique |
| 1.15 | Champ « Envoyer un message à @nom » | champ et sélecteur d’emoji ; Entrée envoie le MP sans quitter le salon et affiche « Message envoyé » ; émojis standard seulement ; champ absent pour soi-même, le compte système, un utilisateur bloqué et les robots non officiels ; une conversation chiffrée renvoie vers la conversation | adapté à rcord : l’effet de l’envoi chez Discord n’est pas documenté ; rester dans le salon suit la consigne du jalon ; les émojis de serveur restent dans le compositeur complet |
| 1.16 | Note privée | dans le profil complet (onglet « À propos ») | identique (déplacée dans le profil complet depuis la refonte 2024) |
| 1.17 | Fermeture par clic dehors et Échap, focus rendu à l’élément d’origine | identique | identique |
| 1.18 | Téléphone : feuille montante en bas d’écran | en 390×844, le popout devient une feuille du bas | identique |
| 1.19 | Couches : jamais masqué par une activité ou Watch Together | couche `--z-popover`, au-dessus de la scène d’activité | identique |
| 1.20 | Volume utilisateur dans un vocal | reste dans le menu contextuel du participant (clic droit), pas dans le popout | adapté à rcord : popout compact, un seul endroit pour régler le volume |
| 1.21 | Confidentialité du profil (Profile Privacy, août 2026) | absent | non fait : réglage de confidentialité de profil hors du jalon |

## 2. Rôles depuis le popout

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 2.1 | `PUT`/`DELETE /guilds/{id}/members/{id}/roles/{id}`, événement de mise à jour du membre, raison au journal d’audit | routes existantes, `GUILD_MEMBER_UPDATE` diffusé, entrée `MemberRoleUpdate` du journal d’audit | identique |
| 2.2 | Droit « Gérer les rôles » (`MANAGE_ROLES`) | droit « Gérer le serveur » (`MANAGE_GUILD`), qui porte la gestion des rôles dans rcord depuis J5 ; `MANAGE_ROLES` y est le droit des permissions de salon | adapté à rcord : modèle de permissions antérieur, inchangé |
| 2.3 | On ne gère qu’un rôle strictement sous son rôle le plus haut | identique, le propriétaire passe outre | identique |
| 2.4 | On n’accorde que les permissions qu’on détient | identique à l’ajout | identique |
| 2.5 | Rang du membre ciblé : la documentation ne l’exige que pour expulser, bannir et renommer | un humain doit aussi être strictement au-dessus du membre ciblé, sauf le propriétaire et sauf pour soi-même ; un robot suit la seule règle du rôle | adapté à rcord : consigne du jalon ; les robots gardent la règle de Discord pour que les boutiques de rôles et les automatisations continuent de servir les membres haut placés |
| 2.6 | Rôles gérés par une intégration et `@everyone` non attribuables | identique (refus serveur, absents du menu « + ») | identique |
| 2.7 | Sans le droit : rôles en lecture seule | pas de `×` ni de `+` | identique |
| 2.8 | Échec : l’interface revient à l’état antérieur | retour immédiat à l’état antérieur et message d’erreur | identique |

## 3. Profil complet

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 3.1 | Fenêtre avec la carte à côté des onglets | `FullProfileModal` (J36) | identique |
| 3.2 | Onglets Board, Activity, Wishlist, Mutual Friends, Mutual Servers | onglets « À propos », « Activité / Records », « Amis en commun », « Serveurs en commun » | adapté à rcord : pas de boutique ni de liste de souhaits ; les widgets de jeux de J36 sont dans « À propos » |
| 3.3 | Ouverture sur un onglet précis depuis le popout | l’ouverture accepte un onglet cible | identique |
| 3.4 | Thème, décoration et effet appliqués au profil complet | identique | identique |
| 3.5 | Serveurs en commun : seulement ceux des deux membres | requête par double appartenance ; aucun serveur dont le lecteur n’est pas membre | identique |

## 4. Thème de profil

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 4.1 | Couleurs principale et d’accent en dégradé deux tons sur tout le profil (Nitro) | `theme.primary` et `theme.accent`, offerts à tous | adapté à rcord : pas de Nitro |
| 4.2 | Sélecteur de couleur libre | palette harmonieuse et champ `#RRGGBB` libre | identique |
| 4.3 | Contraste du texte non documenté | moteur de contraste WCAG 2.1 : texte et voile choisis pour au moins 4,5:1 dans les six thèmes | adapté à rcord : garantie d’accessibilité ajoutée |
| 4.4 | « Synchroniser les thèmes de profil » (le lecteur remplace les thèmes par le sien) | non repris | non fait : réglage du lecteur hors du jalon ; le moteur de contraste garde la lisibilité |
| 4.5 | Thème différent par serveur (Nitro) | surcharge par serveur, vide = profil principal | adapté à rcord : pas de Nitro |

## 5. Décorations d’avatar

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 5.1 | Cadre animé autour de l’avatar, achat en boutique | catalogue fixe de 20 décorations SVG originales, offertes (12 de J55-HS-b, 8 de J55-HS-c) | adapté à rcord : pas de boutique ni de paiement |
| 5.2 | Affichée sur le profil, le popout et dans le chat | popout, profil complet, liste des membres (variante fixe, animée au survol) ; dans le chat derrière la préférence « Afficher les décorations d’avatar dans le chat » (fixe, animée au survol de l’avatar) | adapté à rcord : préférence pour garder le chat sobre |
| 5.3 | Décoration par serveur (Nitro) | surcharge par serveur | adapté à rcord : pas de Nitro |
| 5.4 | Mouvement réduit : décorations figées | variante fixe chargée quand les animations sont réduites | identique |
| 5.5 | Fichiers servis par le CDN de Discord | fichiers SVG servis par l’instance (`/assets/cosmetics/decorations/`), identifiants validés par le serveur, aucune URL externe | adapté à rcord : auto-hébergement, ni pistage ni fuite d’adresse IP |

## 6. Effets de profil

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 6.1 | Effet animé couvrant le profil quand on l’ouvre | 9 effets SVG légers sur le popout et le profil complet (3 ajoutés en J55-HS-c) | identique |
| 6.2 | Mouvement réduit : aucun effet n’anime, même ceux des autres | variante fixe ; « Masquer les cosmétiques des autres membres » les cache | identique |
| 6.3 | Effet par serveur (Nitro) | surcharge par serveur | adapté à rcord : pas de Nitro |

## 7. Plaques de nom (nameplates)

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 7.1 | Illustration derrière le nom dans la liste des membres | 12 plaques en fond de ligne entière (4 ajoutées en J55-HS-c) ; voile WCAG limité à une pastille derrière le texte depuis J55-HS-c | identique |
| 7.2 | Visible aussi dans la liste des MP au survol et sur sa propre barre d’utilisateur | liste des membres et aperçu de l’éditeur | non fait : liste des MP et barre d’utilisateur hors du budget de démarrage du jalon |
| 7.3 | Masquée hors ligne et en invisible | identique | identique |
| 7.4 | Par serveur : non confirmé | surcharge par serveur offerte, vide = profil principal | adapté à rcord : consigne du jalon (cosmétiques du profil et du profil par serveur) |
| 7.5 | Couleur du nom sur la plaque : non documentée | sur une ligne à plaque, nom en texte fort et seconde ligne en texte normal, jamais en couleur de rôle ni en texte atténué | adapté à rcord : seule façon de garantir 4,5:1 sur l’illustration dans les six thèmes (voiles calculés par thème) |

## 8. Éditeur d’avatar et de bannière

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 8.1 | Fenêtre de recadrage à l’envoi d’un avatar ou d’une bannière | `AvatarCropModal`, chargée à la demande, cercle pour l’avatar, 5:2 pour la bannière | identique |
| 8.2 | Repositionner, zoomer, faire pivoter | glisser au pointeur, zoom de 1,0× à 3,0× (curseur, molette, pincement), « Rotation 90° », « Réinitialiser » | identique |
| 8.3 | Clavier et lecteur d’écran (2026) | flèches pour déplacer, `+`/`-` pour zoomer, valeurs annoncées | identique |
| 8.4 | Aperçu | aperçu circulaire exact, avec la décoration active en option | identique |
| 8.5 | Image fixe recadrée | recadrage dans le navigateur : avatar 512×512, bannière 960×384 (5:2 dans la borne existante de 960×540) ; le serveur revalide | identique |
| 8.6 | GIF animé recadré (« Apply » recadre les GIF) | original et rectangle normalisé `crop_x/y/w/h` + `rotation` ; le serveur recadre chaque image dans `spawn_blocking`, plafonds du Pi 4 ; WebP animé réencodé en GIF | adapté à rcord : réencodage en Rust pur sans encodeur WebP animé |
| 8.7 | Avatars et bannières animés réservés à Nitro | offerts | adapté à rcord : pas de Nitro |
| 8.8 | « Annuler » n’envoie rien | « Annuler », Échap ou clic sur le voile ; Échap ne ferme que le recadrage, le focus revient au bouton d’envoi | identique |
| 8.9 | Rotation | sens horaire, même convention pour l’image fixe (navigateur) et l’animation (serveur), vérifiée pixel par pixel dans Chrome | identique |

## 9. Profil par serveur

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 9.1 | Avatar, bio, thème, décoration et effet par serveur ; vide = profil principal | pseudo, avatar (avec recadrage), bio, couleur (existants) plus thème, décoration, effet et plaque, avec aperçu qui reprend le profil principal pour les champs laissés vides | identique |
| 9.2 | Réservé à Nitro | offert | adapté à rcord : pas de Nitro |
| 9.3 | Bannière par serveur | absente | non fait : hors du jalon, qui ne demande que les cosmétiques par serveur |

## 10. Accessibilité

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 10.1 | « Mouvement réduit » : « Synchroniser avec l’ordinateur » ou « Activer » | Paramètres → Accessibilité : « Réduire les animations et décorations de profil », activé d’office sous `prefers-reduced-motion: reduce`, modifiable à la main | adapté à rcord : réglage propre aux profils, à côté du mouvement réduit général existant |
| 10.2 | Effets, décorations et plaques figés en mouvement réduit | variantes fixes des décorations et des effets (les plaques sont fixes) | identique |
| 10.3 | Contraste suffisant | moteur WCAG 2.1, aucune violation axe dans les six thèmes | identique |
| 10.4 | Pas d’indicateur de contraste | ratio affiché en direct sous les couleurs du thème (« 8,2:1 (conforme WCAG AA) ») | adapté à rcord : affichage du moteur de contraste demandé par la consigne |
| 10.5 | Pas d’équivalent | « Masquer les cosmétiques des autres membres » (Paramètres → Accessibilité, par appareil) : thèmes, décorations, effets et plaques des autres ne s’affichent plus ; les siens restent visibles | adapté à rcord : initiative du jalon (section 8), sobriété et confort visuel |

## 11. J55-HS-c : décorations centrées et catalogue enrichi

Lignes ajoutées par J55-HS-c, marquées après l’intégration et le scénario Chrome (six thèmes, 1440 × 900, 1280 × 720 et 390 × 844).

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 11.1 | Décoration centrée sur l’avatar, qui le déborde | 125 % de la face, centrée par `top`/`left` à 50 % et `translate(-50%, -50%)` ; écart mesuré 0 px (±1 px toléré) dans la liste des membres, le popout de 80 px, le profil complet, l’aperçu de l’éditeur et le recadrage | identique |
| 11.2 | Décoration entière, jamais rognée | dessin limité à un rayon de 57,5 sur 120 (débord de 15 à 19,8 % hors du cercle) ; décoration dans la carte et dans chaque conteneur qui rogne, vérifié par le scénario | identique |
| 11.3 | Décorations plus marquées | les 12 décorations redessinées, plus épaisses, sans toucher la face ; 8 nouvelles (Dragon de Jade, Ailes Séraphiques, Géode d’Améthyste, Flammes Astrales, Orage Électrique, Couronne de Roses, Renard Malicieux, Borne Arcade) | adapté à rcord : catalogue de l’instance, identifiants publiés jamais renommés ni retirés |
| 11.4 | Effets de profil variés | effets enrichis et 3 nouveaux (Pétales au vent, Bulles irisées, Lucioles), figés en mouvement réduit | identique |
| 11.5 | Plaques variées | plaques enrichies et 4 nouvelles (circuit, koi, sommets, prairie), chacune limitée à ses couleurs déclarées | adapté à rcord : catalogue de l’instance |
| 11.6 | Lisibilité sur une plaque : non documentée | pastille voilée derrière le nom et la seconde ligne seulement, 4,5:1 au moins sur les six thèmes, au survol compris, rôle et statut compris (plus faible mesure : 5,46:1) | adapté à rcord : exigence WCAG |
| 11.7 | Profil à thème avec un effet : non documenté | le panneau du popout, du profil complet et de l’aperçu de l’éditeur tient 4,5:1 sur le dégradé du thème et sur chaque couleur de l’effet | adapté à rcord : exigence WCAG |
| 11.8 | Chargement à la demande | fichiers statiques chargés seulement à l’affichage ; vignettes de l’éditeur en chargement différé | identique |

## Limites retenues

- Couleurs : `#RRGGBB` uniquement (ou entier de 0 à 16 777 215) ; toute autre forme, URL comprise, est refusée en 400.
- Identifiants de décoration, d’effet et de plaque : seulement ceux du catalogue du serveur.
- Avatar : 512×512 en image fixe, 256×256 en animation (plafond du Pi 4) ; bannière : 960×384 au plus.
- Recadrage : `crop_x`, `crop_y`, `crop_w`, `crop_h` entre 0 et 1, rectangle non vide et entièrement dans l’image, `rotation` parmi 0, 90, 180 et 270.
