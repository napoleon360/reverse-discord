# Parité Discord — Correctifs J58-fix-a

Fiche de référence des sept correctifs de J58-fix-a (conversations secrètes, mentions échappées, Markdown, file des bilans d’échecs, résumés par IA, mode streamer, rôles par réaction). Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`).

## Sources consultées

- `support.discord.com/hc/en-us/articles/218485407-Streamer-Mode-101` (vu par les extraits de recherche le 14 décembre 2026) : réglage de l’application, propre à chaque appareil ; masque les informations personnelles et les liens d’invitation ; coupe les notifications du bureau et les sons ; activation automatique quand OBS ou XSplit est ouvert.
- `discord.com/blog/discord-patch-notes-october-6-2026` (vu par les extraits de recherche le 14 décembre 2026) : une mention échappée par une barre oblique inverse ne doit pas notifier (anomalie corrigée par Discord).
- `support.discord.com/hc/en-us/community/posts/360051343134-Escape-Mentions-everyone` (vu par les extraits de recherche le 14 décembre 2026) : `\@everyone` s’écrit sans notifier.
- `discord.com/blog/meet-dave-e2ee-for-audio-video` et `discord.com/blog/every-voice-and-video-call-on-discord-is-now-end-to-end-encrypted` (vus par les extraits de recherche le 14 décembre 2026) : le chiffrement de bout en bout de Discord (DAVE) couvre la voix et la vidéo, jamais le texte ; Discord n’a pas de conversation texte chiffrée.
- Files d’analyse, résumés par IA et rôles par réaction : pas de comportement Discord documenté pour leurs pannes ou leurs courses ; les lignes concernées décrivent la règle propre à rcord.

## 1. Conversations secrètes : rien de dérivé du texte déchiffré ne part vers le serveur

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 1.1 | Discord n’a pas de messages texte chiffrés de bout en bout | conversations secrètes de rcord (J41) : le texte n’est lisible que sur les appareils des participants | adapté à rcord : absent de Discord |
| 1.2 | Carte d’invitation sous un lien `…/invite/CODE` | aucune carte ni requête `GET /invites/{code}` dans une conversation secrète ; le lien reste du texte cliquable | adapté à rcord : la requête dirait au serveur quel code a été écrit |
| 1.3 | Carte d’activité, fiche de partie, bilan d’échecs sous leur lien | aucune carte, aucune requête `GET /activities/…` ; le lien reste lisible | adapté à rcord : même raison |
| 1.4 | Aperçu de lien, GIF, lien masqué | aucun aperçu ni image distante dans une conversation secrète (un aperçu serait demandé au serveur) ; le texte du lien reste lisible et ouvrable par clic | adapté à rcord : même raison |
| 1.5 | Emoji personnalisé affiché en image | dans une conversation secrète, `<:nom:id>` s’affiche en texte `:nom:` sans requête d’image | adapté à rcord, **à valider** : un cache local d’images d’emojis éviterait la perte visuelle |
| 1.6 | Réponse citée, épingles, transfert, extrait de notification | la citation, la liste des épingles et l’extrait suivent la même règle ; le transfert vers ou depuis une conversation secrète reste refusé (40077) ; les notifications et extraits affichent « 🔒 Message chiffré » | adapté à rcord |
| 1.7 | Pièces jointes | une pièce jointe chiffrée est toujours téléchargée pour être déchiffrée et affichée (le serveur connaît déjà son identifiant) | adapté à rcord : exception notée |
| 1.8 | Réactions, avatars, autocollants | toujours affichés : ces données viennent du serveur, pas du texte déchiffré | adapté à rcord : exception notée |
| 1.9 | Saisie d’emoji dans le compositeur | l’autocomplétion `:nom` affiche les images des emojis de vos propres serveurs pendant la frappe | adapté à rcord, **à valider** : liste connue du serveur, mais la requête suit le préfixe tapé |
| 1.10 | Bloc de code | depuis l’audit 1 J59b, une conversation secrète charge le module commun `CodeBlock` à son ouverture (`loadCodeBlockView`) ; un bloc de code déchiffré n’utilise que cette vue déjà chargée, sinon il s’affiche en texte brut, sans aucune requête | adapté à rcord : le chargement suit l’ouverture de la conversation, jamais l’arrivée d’un message |
| 1.11 | États et thèmes | conversation normale inchangée ; vue secrète vérifiée en Chrome (390×844 compris, six thèmes, aucune requête liée au contenu) | identique pour la conversation normale |

## 2. Mentions échappées

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 2.1 | `\@everyone`, `\@here` ne notifient personne | affichés tels quels, aucune notification, aucun compteur de mentions | identique |
| 2.2 | `\<@id>`, `\<@&id>` ne notifient personne | affichés tels quels, absents de `mentions` et `mention_roles` | identique |
| 2.3 | Mention dans du code | jamais une mention | identique |
| 2.4 | Mention dans une adresse ou le texte d’un lien masqué | jamais une mention | adapté à rcord : règle propre à rcord (ce que l’écran montre), aucune source Discord trouvée pour ces cas |
| 2.5 | Serveur, interface et robots d’accord | une seule table de cas, `docs/protocol/mentions-cases.json`, lue par les tests du serveur, de l’interface et de Nex ; chaque cas porte aussi le texte que produisent le collage brut, `/me` et `/spoiler` (`pasted`, `me`, `me_composer`, `spoiler`, `spoiler_composer`), relu par le serveur | adapté à rcord : garantie testée, absente de la documentation de Discord |
| 2.6 | Durée d’analyse | linéaire en la taille du message | adapté à rcord |
| 2.7 | Mention échappée reprise par un robot, collée en texte brut ou envoyée par `/me` et `/spoiler` | reste échappée : la barre oblique ajoutée tient compte de celles qui précèdent déjà `@` (`\\@everyone` est une barre oblique suivie d’une mention) | adapté à rcord : règle propre à rcord, Discord ne documente pas ces chemins |
| 2.8 | Coller sans mise en forme (`Ctrl+Maj+V`) | aucune mention ne naît d’un collage : jetons, `@everyone`, `@here` et noms (`@nom`, `@rôle`) deviennent du texte ; une adresse reste un lien entier seulement si l’écran la lit comme une adresse dès son premier caractère, sinon elle est échappée comme le reste (`https://exemple.fr:99999/@everyone`) | adapté à rcord, **à valider** (section 8) : Discord colle le texte brut sans rien échapper |
| 2.9 | `/me` et `/spoiler` | une mention tapée dans du code ou dans un lien reste du texte ; un nom après `@` est envoyé tel quel (`@bob_fixa` n’est plus coupé en `@bob\_`), sauf un `~` final que le serveur retire ; une adresse est gardée entière quand l’écran relit le message comme ce lien, sinon ses `@` sont échappés ; `/me` met l’action en italique par `*…*` quand un `_` final ou initial collerait à une mention, ou quand l’action contient `_` sans `*`, et par `_…_` sinon | adapté à rcord : Discord envoie `/me` sans échapper la mise en forme |
| 2.10 | Automatisations (`{username}`, `{server}`) | le nom affiché et le nom du serveur perdent aussi leurs barres obliques inverses, qui pouvaient rendre vivante une mention échappée du modèle (ou échapper une mention vivante) | adapté à rcord : fonction propre à rcord |

## 3. Markdown

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 3.1 | Rendu de la mise en forme Markdown | rendu inchangé, vérifié contre l’ancien analyseur sur un corpus | identique (rendu existant) |
| 3.2 | Message hostile (marques imbriquées, crochets) | durée linéaire, mesurée à 4 000, 16 000 et 64 000 caractères | adapté à rcord : garantie de durée propre à rcord |

## 4. File des bilans d’échecs (activité propre à rcord)

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 4.1 | Pas d’équivalent Discord | quatre bilans au plus en file ou en cours par personne, 400 `40146`, message en français dans l’écran du bilan | adapté à rcord : partage équitable d’un moteur d’instance |
| 4.2 | Pas d’équivalent Discord | un abonné qui perd l’accès (départ ou exclusion du serveur, permission retirée sur le salon, blocage entre lui et un joueur) ne reçoit plus la progression ; un bilan effacé n’en émet plus | adapté à rcord, **à valider** pour la règle du blocage |
| 4.3 | Pas d’équivalent Discord | un bilan supprimé pendant son calcul est arrêté et sa place libérée | adapté à rcord |

## 5. Résumés de conversations par IA

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 5.1 | Discord ne documente pas ses pannes d’IA | une rafale est abandonnée après trois échecs de suite (statut, délai, connexion refusée, dans n’importe quel ordre), dès le premier coup pour une réponse hors format (section 8, décision 9) ; une réussite remet le compte à zéro ; une IA occupée ne compte pas | adapté à rcord : IA locale de l’instance, qui peut tomber |
| 5.2 | Journal | aucun texte de message ni réponse de l’IA dans le journal | adapté à rcord |

## 6. Mode streamer

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 6.1 | Réglage propre à chaque appareil | activation manuelle et quatre effets suivent le compte (toutes les sessions, après F5) ; les détections automatiques restent propres à l’appareil | adapté à rcord, **à valider** : une notification poussée part quand aucun appareil n’est ouvert, le réglage doit donc vivre sur le serveur |
| 6.2 | Coupe les notifications du bureau | coupe aussi les notifications poussées quand aucune session n’est ouverte | adapté à rcord : Discord ne touche pas aux notifications de l’application mobile |
| 6.3 | Masque les informations personnelles | une notification poussée devient « rcord », « Nouveau message » ; le client, lui, ne voile pas ses notifications locales (il masque seulement les données personnelles de l’écran) | adapté à rcord, **à valider** : plus strict que le client, que le correctif devait suivre à l’identique ; une notification poussée arrive sur un appareil sans session ouverte, souvent un téléphone visible pendant un direct (section 8, décision 6) |
| 6.4 | Coupe les sons | notification poussée silencieuse (`silent: true`) | adapté à rcord |
| 6.5 | Activation automatique par OBS ou XSplit | inchangée, propre à l’appareil (bureau) | identique |
| 6.6 | Valeur invalide | 422, rien ne change, l’interface revient à l’état précédent avec un message en français | adapté à rcord |

## 7. Rôles par réaction et Super Réactions

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 7.1 | Discord n’a pas de rôle par réaction natif (robots tiers) | automatisation rcord : réaction ordinaire et Super Réaction du même emoji ajoutées ensemble donnent le rôle une fois | adapté à rcord : fonction propre à rcord |
| 7.2 | Pas d’équivalent | retirer l’une des deux sortes garde le rôle, retirer les deux le retire | adapté à rcord |
