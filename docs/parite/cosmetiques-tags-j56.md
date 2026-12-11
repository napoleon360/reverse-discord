# Parité Discord — Tags de serveur, cosmétiques d’identité, sons d’entrée, icône d’application et indicateur de saisie (J56)

Fiche de référence construite avant le code du jalon J56. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`). Quand la documentation de Discord contredit la consigne du jalon, la consigne l’emporte et la ligne est marquée « adapté à rcord ». Tout ce que Discord vend (boutique, Nitro, boosts) est ici gratuit : c’est la règle du projet, rappelée une fois pour toutes plutôt qu’à chaque ligne.

La fiche complète `profils-popout.md` (J55-HS-b) et `identite-visuelle-sonore.md` (J55-HS-a, J55-HS-c) : décorations, effets, plaques et thème bicolore y sont déjà décrits ; on ne reprend ici que ce que J56 change ou ajoute.

## Sources consultées

Vues par les extraits de recherche (lecture directe de `support.discord.com` refusée aux robots) :

- Server Tags (`support.discord.com/hc/en-us/articles/31444248479639`) : étiquette de 4 caractères au plus, non unique, alphanumérique avec quelques caractères spéciaux, sans emoji ni espace ; associée à un badge et une couleur choisis par le propriétaire ou un administrateur, identiques pour tous les membres ; un seul tag porté à la fois ; affichée à côté du nom dans le chat, la liste des membres et la liste des MP ; un clic ouvre le profil du serveur, d’où l’on peut postuler s’il accepte les candidatures ; retrait par le `×` de Paramètres → Profils → Tag de serveur ; si le serveur perd le droit au tag, le tag est retiré de tous les profils.
- Nameplates FAQ (`30408457944215`) et Display Name Styles FAQ (`33833879643927`) : plaque derrière le nom dans la liste des membres et des MP, visible de tous, masquée hors ligne ou en invisible ; styles de nom (police, couleur, effet animé), désactivables pour soi dans Accessibilité.
- Avatar Decorations (`13410113109911`), Profile Effects (`17828465914263`), Profile Frames FAQ (`40775065582615`), Shop FAQ (`17162747936663`), Custom Profiles (`4403147417623`) : décorations autour de l’avatar, effets joués à l’ouverture du profil, cadres qui entourent la carte du profil.
- Custom App Icon (`17503907209239`) : choix parmi des icônes fournies (aucun envoi), réglage propre à chaque appareil, sur ordinateur seulement l’icône affichée dans l’application.
- Soundboard FAQ (`12612888127767`) et `docs.discord.com/developers/resources/soundboard` : jouer un son demande `SPEAK` et `USE_SOUNDBOARD`, plus `USE_EXTERNAL_SOUNDS` pour un son d’un autre serveur ; permission réglable par rôle et par salon ; les robots ne jouent pas de sons.
- Badges (`360035962891`) : certains badges se masquent depuis Modifier le profil, d’autres (anciens programmes) jamais.

Sources secondaires, jamais seules pour une ligne marquée « identique » : guide `positioniseverything.net` sur les sons d’entrée (Paramètres → Voix & Vidéo → Soundboard → Sons d’entrée, un son pour tous les serveurs ou un par serveur, micro non coupé ni sourdine), blog `discord.com/blog/how-to-customize-your-discord-profile`, fils de la communauté `support.discord.com/hc/*/community/posts/…`.

## 1. Tags de serveur

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 1.1 | Le tag se règle dans les paramètres du serveur par le propriétaire ou un administrateur | Paramètres du serveur → Identité / Tag (aperçu en direct, texte refusé signalé au fil de la saisie, suppression en deux temps), permission `MANAGE_GUILD`, journal d’audit (`guild_tag_update`, `guild_tag_delete`) | identique |
| 1.2 | Débloqué par trois boosts | aucun déblocage : tout serveur peut avoir un tag | adapté à rcord : pas de boosts ni de Nitro |
| 1.3 | Texte de 4 caractères au plus, alphanumérique et quelques caractères spéciaux, sans emoji ni espace | 2 à 4 caractères ASCII `[A-Za-z0-9]`, refus de tout autre caractère (Unicode invisible, RTL, homoglyphes) | adapté à rcord : consigne du jalon, plus stricte contre l’usurpation |
| 1.4 | Badge choisi dans une liste fournie par Discord | 20 badges géométriques SVG servis par l’instance, liste blanche côté serveur | identique |
| 1.5 | Couleur du badge choisie par le serveur, la même pour tous | couleur `#RRGGBB` du serveur ; texte noir ou blanc choisi par luminance pour garder 4,5:1 | identique |
| 1.6 | Plusieurs tags par serveur | un tag par serveur | adapté à rcord : consigne du jalon |
| 1.7 | Un seul tag porté à la fois, choisi dans Paramètres → Profils | sélecteur « Tag de serveur » de Paramètres → Profils parmi les serveurs dont on est membre et qui ont un tag ; option « Aucun » | identique |
| 1.8 | Retrait par le `×` du tag porté | choix « Aucun tag » de Paramètres → Profils (`active_tag_guild_id: null`) | identique |
| 1.9 | Tag affiché à côté du nom dans le chat, la liste des membres, la liste des MP | pastille dans les messages de salon et de MP, la liste des membres, la liste des MP (conversations à deux), le popout et le profil complet | identique |
| 1.10 | Clic sur le tag : profil du serveur, candidature possible | mini-popover : badge, texte, nom et icône du serveur, nombre de membres et « Rejoindre » seulement si le serveur est découvrable et que l’on n’en est pas banni ; sinon badge, texte et « Serveur privé », rien d’autre | adapté à rcord : garde-fou vie privée de la consigne (aucune fuite d’un serveur privé) |
| 1.11 | Tag retiré des profils si le serveur perd le droit au tag | tag retiré de tous les porteurs à la suppression du tag, du serveur, ou au départ, à l’expulsion, au bannissement du membre ; `USER_UPDATE` diffusé aussitôt | identique |
| 1.12 | Modification du tag vue partout | `GUILD_UPDATE` (champ `tag`) pour les membres et `USER_UPDATE` pour chaque porteur, vus dans les autres serveurs et les MP | identique |
| 1.13 | Modération par Discord d’un tag abusif | l’administrateur de l’instance réinitialise un tag (Administration → Serveurs), entrée au journal d’audit du serveur et au journal de sécurité | adapté à rcord : l’hôte de l’instance tient le rôle de Discord |
| 1.14 | Masquer les tags des autres | « Masquer les cosmétiques des autres membres » (Accessibilité → Profils, J55-HS-b) masque aussi les tags | adapté à rcord : réglage existant réutilisé |
| 1.15 | Clic sur le tag dans la liste des membres | la pastille de la liste n’est pas un bouton : la ligne ouvre le popout, dont la pastille ouvre la carte du tag | adapté à rcord : pas de bouton dans un bouton (accessibilité) |

## 2. Décorations d’avatar

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 2.1 | Décorations autour de l’avatar, achetées en boutique | catalogue de 26 décorations SVG gratuites : les 20 existantes, identifiants inchangés, plus 6 nouvelles (anneau orbital, laurier, pixel, cristal, chat, constellation) | adapté à rcord : gratuit, aucun identifiant existant touché |
| 2.2 | Décoration figée sous « Réduire les animations » | variante `.still.svg` choisie quand le système ou Accessibilité réduit les animations | identique |
| 2.3 | Décorations envoyées par les utilisateurs | refusées ; décorations PNG ou GIF envoyées par l’administrateur de l’instance seulement (vérification des octets réels, 512 Kio, 512 × 512, 64 images au plus, image fixe extraite du GIF) | adapté à rcord : instance auto-hébergée, l’hôte choisit ses visuels |
| 2.4 | Retrait d’une décoration | option « Aucune » (`null`) ; une décoration d’instance supprimée retire la sélection des profils qui la portaient | identique |
| 2.5 | Calque sans effet sur les clics | `pointer-events: none` sur toutes les décorations | identique |

## 3. Effets et cadres de profil

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 3.1 | Effets animés joués à l’ouverture du profil | 12 effets : les 9 existants plus pluie fine, confettis, grille rétro | adapté à rcord : gratuit |
| 3.2 | Effets coupés par « Réduire les animations » | variante figée, y compris pour les effets existants | identique |
| 3.3 | Cadres qui entourent la carte du profil | 6 cadres SVG (filet doré, double trait, coins ornés, néon discret, pointillé, gravure) dans le popout, le profil complet et l’aperçu, sans capter les clics | identique |
| 3.4 | Cadre par serveur | cadre global seulement | adapté à rcord : consigne du jalon (surcharge par serveur exigée pour le thème et le son d’entrée seulement) |

## 4. Plaques de nom

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 4.1 | Plaque derrière le nom dans la liste des membres | 12 plaques existantes (J55-HS-b et J55-HS-c), voile WCAG par thème | identique |
| 4.2 | Plaque dans la liste des MP | non faite | non fait : budget du paquet de démarrage, déjà noté en J55-HS-b (7.2 de `profils-popout.md`) |
| 4.3 | Plaque masquée hors ligne | identique | identique |

## 5. Styles de nom d’affichage

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 5.1 | Plusieurs polices | 5 polices système : Défaut, Mono, Serif éditorial, Condensé, Arrondi | adapté à rcord : polices du système seulement (aucune police distante, CSP) |
| 5.2 | Couleur unie ou dégradé, effets animés | couleur unie ou dégradé doux de deux couleurs ; aucune animation | adapté à rcord : lisibilité et mouvement réduit |
| 5.3 | Lisibilité sur le fond | couleur rapprochée du texte du thème tant que le contraste n’atteint pas 4,5:1 sur la surface la plus défavorable du thème (sélection) ; pour un dégradé, 17 nuances intermédiaires vérifiées | adapté à rcord : WCAG AA exigé par la consigne |
| 5.4 | Couleur de rôle dans un serveur | police toujours appliquée ; dans un serveur, une couleur de rôle explicite l’emporte sur la couleur du style ; en MP et dans le profil, style complet | adapté à rcord : règle de priorité de la consigne |
| 5.5 | Désactiver les styles des autres | « Masquer les cosmétiques des autres membres » masque aussi styles de pseudo et tags, dans les messages, les MP et la liste des membres | identique |

## 6. Thème de profil bicolore

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 6.1 | Couleurs primaire et d’accent du profil | existant (J36, J55-HS-b) | identique |
| 6.2 | Thème par serveur | surcharge par serveur existante, résolution serveur, puis profil principal, puis défaut ; nettoyée au départ du serveur (ligne de membre supprimée) | identique |
| 6.3 | Lisibilité de la carte | moteur WCAG existant ; J56 l’éprouve sur `#FFFFFF` + `#FFFF00` et sur le cadre | adapté à rcord : WCAG AA garanti |

## 7. Badges du profil

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 7.1 | Certains badges se masquent | Paramètres → Profils → Badges : masquer chaque badge personnel | identique |
| 7.2 | Ordre des badges fixé par Discord | ordre libre par les boutons Monter et Descendre, utilisables au clavier, le focus suivant le badge déplacé ; pas de glisser-déposer | adapté à rcord : consigne du jalon (ordre au clavier) |
| 7.3 | Badges de Discord (staff, système) ni masquables ni falsifiables | badges système, officiel, robot, administrateur de l’instance et modérateur de serveur verrouillés : toujours affichés, en tête, refusés dans l’ordre et les masques | identique |
| 7.4 | Réglage vu par tous | ordre et masques en base, appliqués par le serveur pour les autres, synchronisés par `USER_UPDATE` | identique |

## 8. Son d’entrée

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 8.1 | Paramètres → Voix & Vidéo → Soundboard → Sons d’entrée, un son pour tous les serveurs ou un par serveur | son global dans Paramètres → Profils (sons intégrés, bouton « Écouter »), surcharge dans Profil de serveur (sons du serveur et sons intégrés, « Comme votre profil principal ») ; résolution serveur puis global ; option « Aucun son » | adapté à rcord : réglé avec les autres éléments d’identité ; un son propre à un serveur ne se choisit que dans ce serveur |
| 8.2 | Son joué à l’arrivée dans un salon vocal | joué chez chaque auditeur du salon rejoint, à volume modéré (50 % du volume du soundboard) | identique |
| 8.3 | `SPEAK` et `USE_SOUNDBOARD` requis | permission `USE_SOUNDBOARD` ajoutée (bit 23, donnée à tous les rôles existants qui avaient `SPEAK`), plus `SPEAK`, et pas de sourdine imposée par le serveur | identique |
| 8.4 | Son d’un autre serveur avec `USE_EXTERNAL_SOUNDS` | son intégré partout ; son d’un serveur seulement dans ce serveur, sinon ignoré sans bruit | adapté à rcord : pas de diffusion d’un son d’un serveur à des personnes qui n’en sont pas membres |
| 8.5 | Anti-abus | une fois par 30 s par personne côté serveur, ce qui couvre aussi une reconnexion | adapté à rcord : consigne du jalon |
| 8.6 | Salon AFK, auditoire d’une conférence | jamais joué dans une conférence ni pour un auditeur de conférence ; rcord n’a pas de salon AFK | adapté à rcord : pas de salon AFK dans rcord, conférence exclue par la consigne |
| 8.7 | Couper les sons d’entrée des autres | « Jouer les sons d’entrée vocal » dans Voix & Vidéo, et sourdine soundboard par membre existante | adapté à rcord : consigne du jalon |

## 9. Icône d’application et indicateur de saisie

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 9.1 | Icônes fournies, aucun envoi | 6 variantes embarquées (Classique, Aurore, Braise, Forêt, Nuit, Pétale) | identique |
| 9.2 | Sur ordinateur, seule l’icône dans l’application change | navigateur : favicon de l’onglet ; `rcord.exe` : icône de la fenêtre et de la zone de notification, réappliquée au démarrage | adapté à rcord : `rcord.exe` contrôle sa fenêtre |
| 9.3 | Réglage propre à chaque appareil | préférence du compte (`app_icon`), donc la même sur tous les appareils | adapté à rcord : consigne du jalon (« préférence persistée ») |
| 9.4 | Indicateur de saisie (trois points) | 4 styles : points, vague, barre, clavier, choisis dans Apparence & Thèmes ; figés sous « Réduire les animations » | adapté à rcord : consigne du jalon |

## 10. États, accessibilité, interactions

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 10.1 | Aperçu en direct dans l’éditeur de profil | aperçu de la carte, d’un message et d’une ligne de membre | identique |
| 10.2 | Erreurs d’enregistrement affichées | message français par champ refusé | identique |
| 10.3 | Mode streamer | aucune donnée nouvelle à masquer (le tag n’expose pas de serveur privé) | identique |
| 10.4 | Export des données personnelles | cosmétiques, tag porté, badges, son d’entrée, surcharges de profil de serveur dans l’export | identique |
