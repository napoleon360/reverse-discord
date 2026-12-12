# Parité Discord — Messages programmés, salons Spoiler et salons Médias (J58a)

Fiche de référence construite avant le code du jalon J58a. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`).

## Sources consultées

- `docs.discord.com/developers/resources/channel` (lu directement le 11 décembre 2026) : type `GUILD_MEDIA` (16), « salon qui ne contient que des fils, comme `GUILD_FORUM` » ; publication par « Start Thread in Forum or Media Channel » avec `SEND_MESSAGES` ; premier message avec au moins un contenu, un embed, un sticker ou un fichier ; `available_tags` (20 au plus, nom de 20 caractères), `applied_tags` (5 au plus par publication), `default_reaction_emoji`, `default_sort_order` (`LATEST_ACTIVITY` ou `CREATION_DATE`), `default_thread_rate_limit_per_user`, `topic` ; drapeaux `PINNED` (publication épinglée en tête), `REQUIRE_TAG` (étiquette obligatoire), `HIDE_MEDIA_DOWNLOAD_OPTIONS` (salons Médias seulement), `IS_SPOILER_CHANNEL` (`1 << 21`, « oblige à choisir de voir le contenu », interdit sur un salon NSFW ou une scène).
- `creator-support.discord.com/hc/articles/14346342766743` (Media Channels FAQ, vue par les extraits de recherche, lecture directe refusée) : salon en bêta, publications comme un forum en vue galerie pour ranger vidéos, photos et fichiers ; création par « + » à côté d’une catégorie puis type « Médias » ; une seule vignette par publication ; liaison facultative à un abonnement de serveur (contenu flouté pour les non-abonnés).
- `support.discord.com/hc/en-us/articles/40248967926167` (Spoiler Channels FAQ, vue par les extraits de recherche et par `androidauthority.com/discord-spoiler-channels-3687547`) : interrupteur « Salon spoiler » sous « Visibilité du contenu » dans Modifier le salon (ordinateur et web) ; salons texte, vocaux, forums et annonces ; à la première entrée, un avis montre le nom et le sujet du salon avec « Entrer » ou « Partir » ; l’avis ne revient plus pour ce salon une fois accepté ; ne protège pas des spoilers postés ailleurs.
- Messages programmés : aucune fonction native chez Discord à la date du jalon (`support.discord.com/hc/*/community/posts/25679222372631`, `22640167581975`, `13873673436183` : demandes de la communauté ; robots tiers comme `github.com/Taaku18/discord-message-scheduler`). La référence fonctionnelle est donc la consigne du jalon ; chaque ligne de la partie 1 est marquée « adapté à rcord » puisqu’il n’existe rien d’identique.

## 1. Messages programmés (pas d’équivalent Discord)

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 1.1 | Point d’entrée dans le menu « + » du compositeur | sur téléphone, « Programmer l’envoi » dans le menu « + » (« Plus d’actions ») ; sur ordinateur, bouton horloge parmi les actions visibles du compositeur | adapté à rcord : sur ordinateur, les actions du compositeur de rcord sont en ligne, sans menu « + » |
| 1.2 | Clic droit ou appui long sur le bouton d’envoi | clic droit, appui long de 500 ms ou Maj+F10 sur le bouton d’envoi ouvrent « Programmer l’envoi » | adapté à rcord : pas d’équivalent Discord |
| 1.3 | Sélecteur de date et d’heure dans le fuseau local, raccourcis | « Dans 1 h », « Ce soir » (« Demain soir » après 20 h), « Demain matin », « Lundi matin », date et heure libres, fuseau et décalage affichés | adapté à rcord : pas d’équivalent Discord |
| 1.4 | Échéance de 1 min à 30 jours | refus serveur hors bornes (`40135`), bornes reprises par le sélecteur | adapté à rcord : pas d’équivalent Discord |
| 1.5 | 25 messages en attente par utilisateur, réglable par l’instance | `RCORD_SCHEDULED_MESSAGES_MAX` (1 à 100, 25 par défaut), refus `40134` | adapté à rcord : pas d’équivalent Discord |
| 1.6 | Salon ou MP, réponse, message silencieux, pièces jointes | tout est gardé et appliqué à l’envoi ; pas de programmation dans un fil, dans la discussion d’un salon vocal, ni depuis un message éphémère ou une commande | adapté à rcord : pas d’équivalent Discord ; fils exclus, voir section 11 |
| 1.7 | Refus dans une conversation secrète | refus `40136` à la création et à la modification ; échec « secret » si la conversation devient chiffrée avant l’échéance | adapté à rcord : pas d’équivalent Discord |
| 1.8 | Pièces jointes réservées sur le quota, libérées à l’annulation ou à l’échec | réservation au téléversement, rattachement à l’envoi, fichiers effacés à l’annulation, à l’échec ou à la purge | adapté à rcord : pas d’équivalent Discord |
| 1.9 | Revérification complète à l’échéance | compte de l’auteur actif (un compte suspendu n’envoie rien, échec « suspended »), `VIEW_CHANNEL`, `SEND_MESSAGES`, `ATTACH_FILES`, exclusion, bannissement, règlement, blocage, mode lent (report de 15 min au plus), AutoMod, mentions recalculées avec les permissions de l’auteur à l’échéance (rcord n’a pas de champ `allowed_mentions` ; un `@everyone` sans le droit reste du texte) | adapté à rcord : pas d’équivalent Discord |
| 1.10 | Échec : statut, raison, notification à l’auteur, boîte de réception | statut `failed` et raison lisible, `SCHEDULED_MESSAGE_UPDATE` à l’auteur seul, notification à l’écran, section « Messages programmés non envoyés » de la boîte de réception | adapté à rcord : pas d’équivalent Discord |
| 1.11 | Message cité supprimé entre-temps | envoi sans notifier l’auteur cité ; la réponse garde son lien et affiche la mention habituelle « Message d’origine indisponible » | adapté à rcord : pas d’équivalent Discord |
| 1.12 | Serveur arrêté pendant une échéance | au redémarrage, ce qui est dû depuis moins de 15 min part, le reste passe en échec « échéance manquée » | adapté à rcord : pas d’équivalent Discord |
| 1.13 | Synchronisation des appareils de l’auteur | `SCHEDULED_MESSAGE_CREATE`, `_UPDATE`, `_DELETE`, jamais aux robots | adapté à rcord : pas d’équivalent Discord |
| 1.14 | Export des données et suppression du compte | l’export contient les messages programmés ; la suppression du compte les efface avec leurs pièces jointes | adapté à rcord : pas d’équivalent Discord |
| 1.15 | Indicateur dans le compositeur, tiroir de gestion | puce « N message(s) programmé(s) ici · Gérer » ; tiroir « Messages programmés » (ici ou partout) : modifier, replanifier, envoyer maintenant, annuler, raison d’échec, copier le texte complet d’un échec ou d’une annulation, aller au message envoyé | adapté à rcord : pas d’équivalent Discord |

## 2. Salons Spoiler

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 2.1 | Interrupteur « Salon spoiler » dans Modifier le salon | interrupteur « Salon spoiler » dans Modifier le salon, avec son explication | identique |
| 2.2 | Salons texte, vocaux, forums, annonces | salons texte (annonces comprises), forums et Médias ; refusé ailleurs | non fait pour les salons vocaux et les scènes : leur discussion écrite n’applique pas le masquage, voir section 11 |
| 2.3 | Avis à la première entrée (nom et sujet), « Entrer » ou « Partir », mémorisé par salon | bannière permanente « Salon spoiler : les messages sont masqués par défaut » et voile sur chaque message | adapté à rcord : chaque message demande déjà son propre choix, un avis d’entrée en plus serait redondant |
| 2.4 | Contenu masqué tant que le membre n’a pas choisi de le voir | texte et pièces jointes voilés jusqu’au clic, selon la préférence « Afficher les spoilers » (au clic, au survol, toujours, jamais) | adapté à rcord : le choix se fait message par message et suit la préférence d’affichage existante |
| 2.5 | Permission de gestion du salon, journal d’audit | `MANAGE_CHANNELS`, entrée `CHANNEL_UPDATE` avec l’ancien et le nouvel état | identique |
| 2.6 | Aucune fuite hors du salon (notifications, boîte de réception, recherche, réponses, transferts) | notifications poussées, boîte de réception, recherche, réponses citées et aperçus de transfert affichent « Spoiler » ; le texte transféré reste sous un seul voile, titres, sous-textes et citations compris, y compris quand on transfère à son tour un transfert posté dans le salon ou que le texte finit par `|` ; le nom d’un fichier marqué spoiler n’apparaît dans aucun extrait (« 📎 Spoiler ») ; la vue « Signets » garde le voile du message et ne nomme pas un fichier spoiler ; le marquage est figé à l’envoi | identique |
| 2.7 | Aperçus de liens | aperçus de liens non affichés tant que le message est voilé, affichés au clic avec lui | adapté à rcord : l’aperçu suit le voile du message au lieu d’un floutage séparé, ce qui ne laisse rien deviner de la page liée |

## 3. Salons Médias

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 3.1 | Création par « + » d’une catégorie, type « Médias » | type « Médias » dans la création de salon, depuis le « + » d’une catégorie ou de la liste | identique |
| 3.2 | Publications comme un forum, commentables | publication = fil ; commentaires dans le panneau latéral ouvert depuis la vignette | identique |
| 3.3 | Au moins un média par publication | refus `40138` côté serveur, vérification avant envoi côté client | identique |
| 3.4 | Titre | titre facultatif ; à défaut, première ligne du texte, sinon nom du premier fichier, sinon « Publication » ; « Publication » aussi quand cette première ligne contient un spoiler `||…||` ou que ce premier fichier est marqué spoiler ; dans un salon Médias Spoiler, toujours « Publication » à défaut de titre | adapté à rcord : la consigne rend le titre facultatif ; le titre déduit ne doit pas montrer hors du voile ce que le salon masque |
| 3.5 | Étiquettes (20 par salon, 5 par publication), étiquettes modérées, étiquette obligatoire | mêmes limites, étiquettes modérées, interrupteur « Étiquette obligatoire » (`40139`), filtres par étiquette | identique |
| 3.6 | Tri par activité ou par date de création | « Récentes » (création) ou « Actives » (activité) | identique |
| 3.7 | Publication épinglée en tête | épinglage par les modérateurs, publication épinglée en tête et sur deux colonnes | identique, avec une initiative de mise en avant |
| 3.8 | Mode lent, permissions | `SEND_MESSAGES` et `ATTACH_FILES` pour publier, `MANAGE_THREADS` pour épingler et gérer ; mode lent réglable dans « Modifier le salon » (forums et Médias), qui espace les publications et les réponses d’un même membre (429 `40031`, « Mode lent : réessayez dans N s ») | adapté à rcord : un seul délai pour les publications et les réponses, là où Discord sépare le mode lent des publications et celui des messages dans les publications ; le serveur de rcord tient une marque par membre et par salon |
| 3.9 | Grille de vignettes, une vignette par publication | grille adaptative (`aspect-ratio`, `loading="lazy"`), première image ou vidéo en vignette, badges vidéo, GIF et multiple, flou spoiler, navigation au clavier ; case « Spoiler » sur chaque fichier du formulaire de publication (aperçu flouté, vignette voilée ensuite) ; échec de chargement annoncé avec « Réessayer » au lieu d’une galerie vide | identique |
| 3.10 | Masquer les options de téléchargement des médias | — | non fait : un fichier affiché reste téléchargeable, l’option ne protégerait rien ; voir section 11 |
| 3.11 | Réaction par défaut des publications | — | non fait : absente des forums de rcord, voir section 11 |
| 3.12 | Liaison à un abonnement de serveur | — | adapté à rcord : pas d’abonnement payant sur une instance auto-hébergée |
