# Fiche de parité : commandes intégrées au client et bot officiel dans l’interface (J51d-2)

Fiche du jalon J51d-2 (5 décembre 2026). Echo, le compagnon local du client, disparaît : ses commandes que seul le client peut rendre deviennent des commandes intégrées de rcord, sans nom ni icône d’Echo ; tout le reste passe par Nex, le bot officiel de l’instance (`docs/parite/echo-vers-nex.md`). La référence est Discord : ses commandes intégrées (« Built-in ») et la façon dont son client présente une application officielle.

Chaque ligne est marquée :

- **identique** ;
- **adapté à rcord**, avec la raison ;
- **non fait**, avec la raison ; la ligne est reprise en section 11 d’`ETAT_PROJET.md`.

## Sources consultées (5 décembre 2026)

- Slash Commands FAQ : la permission « Utiliser les commandes de l’application » ne touche pas les commandes intégrées (`/giphy`, `/nick`, `/me`). https://support-apps.discord.com/hc/en-us/articles/26501837786775-Slash-Commands-FAQ
- Server Nicknames : `/nick` change le pseudo de serveur depuis le compositeur. https://support.discord.com/hc/en-us/articles/219070107-Server-Nicknames
- Markdown Text 101 : spoiler par `||texte||`, italique, sous-texte. https://support.discord.com/hc/en-us/articles/210298617
- Application Commands (noms uniques par application et par portée, plusieurs applications peuvent prendre le même nom) : https://docs.discord.com/developers/interactions/application-commands
- Slash Commands are Here! (sélecteur : icônes des applications, commandes rangées par source) : https://discord.com/blog/slash-commands-are-here
- Using Apps on Discord et How to Use Apps (badge « APP », commandes d’une application en MP) : https://support.discord.com/hc/en-us/articles/21334461140375-Using-Apps-on-Discord et https://support-apps.discord.com/hc/en-us/articles/26593412574359-How-to-Use-Apps
- Fils de forum communautaires de support.discord.com sur `/shrug`, `/tableflip`, `/unflip`, `/me` (« Retire the /commands », « built-in slash commands now erase your message », « /me type messages won’t let me send them ») : comportement constaté, non documenté officiellement.
- Les pages de support.discord.com répondent 403 aux lectures automatiques : les extraits viennent de la recherche, les comportements non documentés sont signalés.
- Code rcord lu : `apps/desktop/ui/src/lib/companion.ts`, `echoRun.ts`, `components/Composer.svelte`, `SlashMenu.svelte`, `DmConversation.svelte`, `OnboardingTour.svelte`, `lib/store.ts` ; `bots/nex-rcord/nex_rcord/cogs/*.py` (registre des commandes) ; `crates/rcord-server/src/official_bot.rs`, `gateway/presence.rs`.

## 1. Commandes intégrées (client)

- [x] `/shrug [texte]` ajoute `¯\_(ツ)_/¯` au message. — **identique**.
- [x] `/tableflip [texte]` et `/unflip [texte]`. — **identique** (comportement constaté sur Discord).
- [x] `/me <action>` envoie l’action en italique. — **identique**.
- [x] `/spoiler <texte>` envoie le texte masqué (`||texte||`). — **adapté à rcord** : Discord ne documente plus cette commande (le spoiler passe par `||…||` ou la sélection) ; rcord la garde parce qu’elle existait déjà et ne coûte rien.
- [x] Ces cinq commandes marchent dans un salon, un fil, un MP, un groupe et une conversation secrète (la transformation est faite avant le chiffrement). — **identique**.
- [x] `/status`, alias `/statut` : sans argument, affiche la présence et le statut personnalisé ; `en ligne`, `absent`, `occupé`, `invisible` changent la présence ; `off` efface le statut ; un texte suivi d’une durée facultative pose un statut personnalisé qui expire seul. — **adapté à rcord** : Discord n’a pas cette commande (la présence se règle depuis l’avatar) ; elle reste parce qu’Echo l’offrait et qu’un robot ne peut pas changer la présence d’une personne.
- [x] `/note <texte>`, alias `/memo` : range une note dans Messages enregistrés sans quitter le salon, avec un lien vers le salon d’origine. — **adapté à rcord** : pas d’équivalent sur Discord ; même raison (un robot n’écrit pas dans les notes d’une personne).
- [x] `/password [longueur] [simple]`, alias `/mdp` : mot de passe tiré par le générateur cryptographique du navigateur, montré dans une fenêtre avec « Copier » et « Un autre », jamais envoyé ni enregistré. — **adapté à rcord** : pas d’équivalent sur Discord ; un mot de passe ne doit transiter ni par le serveur ni par un robot.
- [x] `/diagnostics` : fiche technique de la session (versions, transport vocal, micro, CSP, connexion, latences de l’API, du gateway et de la voix) et rapport anonymisé à copier. — **adapté à rcord** : Discord n’expose pas ces mesures par une commande ; la partie « client » de l’ancien `/ping` (latences de l’onglet et de la voix) y est rangée, Nex garde `/ping` pour sa propre latence.
- [x] Dans une conversation secrète, `/note` est refusé : il enverrait au serveur, en clair, un texte tapé dans une conversation chiffrée. — **adapté à rcord** (E2EE propre à rcord).
- [x] La permission « Utiliser les commandes de l’application » ne bloque pas les commandes intégrées. — **identique** : elles ne passent pas par le serveur d’interactions.
- [x] Erreurs (argument manquant, statut trop long, Messages enregistrés indisponible, trop d’envois) affichées en français sous le compositeur, rien n’est envoyé. — **identique** dans l’esprit (Discord garde le texte et signale l’erreur).

## 2. Sélecteur `/` et homonymes

- [x] Les commandes intégrées sont listées dans le menu `/` avec l’icône de rcord et la mention « Intégrée à rcord », à côté des commandes des applications, chacune sous sa source. — **identique** (Discord range ses commandes intégrées sous l’icône Discord).
- [x] Une application peut déclarer une commande du même nom : les deux entrées sont listées ; celle que vous choisissez dans le menu est celle qui part, même après avoir tapé les arguments. — **identique** (le choix dans le sélecteur fait foi).
- [x] Sans choix dans le menu, un nom tapé en entier appelle la commande intégrée, pas l’application homonyme. — **adapté à rcord** : Discord ne documente pas ce cas ; rcord privilégie la commande intégrée pour qu’un `/note` ou un `/password` ne parte jamais vers un robot tiers par mégarde.
- [x] Nex ne déclare aucune commande racine qui porte le nom d’une commande intégrée (vérifié par un test de Nex). — **adapté à rcord** (garde-fou propre au bot officiel).

## 3. Ce que faisait Echo et où le retrouver

- [x] `/help` : aide de Nex (`/help`), commandes intégrées décrites dans le menu `/`. — **adapté à rcord** : l’aide d’un robot remplace l’aide du compagnon.
- [x] `/poll`, `/sondage` : sondage natif par le bouton « + » du compositeur (« Sondage »), ou `/fun sondage` de Nex. — **identique** (Discord crée ses sondages depuis le « + », sans commande).
- [x] `/team`, `/teams`, `/equipes` : `/fun equipes nombre noms` de Nex (liste de noms ou salon vocal de l’appelant). — **identique** à l’ancien comportement.
- [x] `/roll`, `/coin`, `/pick`, `/oracle`, `/remind`, `/timer`, `/pomodoro`, `/time`, `/calc`, `/convert`, `/rate`, `/afk`, `/stats`, `/recap`, `/ask`, `/serverinfo`, `/userinfo`, `/ping` : commandes de Nex (voir `docs/parite/echo-vers-nex.md`). — **adapté à rcord**.
- [x] `/echo` et `/clear` : retirés, sans objet (plus de fil local à effacer, plus de robot homonyme à départager). — **adapté à rcord**.
- [x] Explications d’erreurs (mode lent, AutoMod, exclusion, fichier trop lourd, MP refusé, appel refusé, fil officiel en lecture seule) : bulle d’information en français avec, selon le cas, « Ouvrir Confidentialité » ou « Voir les personnes bloquées ». — **adapté à rcord** : la carte locale d’Echo devient une bulle du client, l’action est gardée.
- [ ] `/recap non-lus` et le résumé local dans un MP ou un groupe entre personnes. — **non fait** : Nex ne lit pas les conversations privées entre personnes et `/recap` de Nex lit un salon ; repris en section 11 pour J51e.
- [ ] Commandes du compagnon (`/calc`, `/roll`, `/timer`…) dans un MP ou un groupe entre personnes et dans une conversation secrète. — **non fait** : Nex n’y est pas ; ses commandes marchent dans les salons et dans la conversation privée avec Nex. Repris en section 11 pour J51e.
- [x] Données d’Echo restées sur l’appareil (minuteurs en cours, taux de change saisis) : effacées du navigateur au premier lancement ; minuteurs et taux se recréent dans Nex (`/timer`, `/rate definir`). — **adapté à rcord** (signalé dans le guide de mise à jour).

## 4. Bot officiel dans l’interface

- [x] Badge **OFFICIEL** lisible : liste des membres (à la place du badge BOT, qui reste aux robots tiers), profil (« Bot officiel de l’instance »), en-tête de la conversation, auteur des messages, entrée épinglée des messages privés. Sur téléphone, l’en-tête réduit le badge à son bouclier (nom accessible « Robot officiel de l’instance ») pour garder le nom lisible. — **adapté à rcord** : Discord marque une application vérifiée d’une seule étiquette ; rcord réserve **OFFICIEL** au compte système et au bot désigné par l’instance, jamais à un robot tiers.
- [x] Ouvrir la conversation avec Nex sans serveur commun, depuis l’accueil des messages privés (entrée épinglée), la visite d’accueil et le profil de Nex. — **adapté à rcord** (Discord ouvre le MP d’une application depuis son profil).
- [x] En-tête de la conversation avec Nex : bouton « Aide » (`/help`). Ni appel, ni vidéo, ni conversation secrète, ni tableau blanc avec un robot. — **adapté à rcord** : raccourci propre au bot officiel.
- [x] Menu du serveur : « Configurer Nex » (`/config voir`) pour les membres qui gèrent le serveur, seulement quand Nex est membre du serveur (l’entrée disparaît en direct s’il en est expulsé), lancé dans le salon textuel ouvert, réponse visible par vous seul. — **adapté à rcord** : `/config voir` règle Nex pour un serveur (permission « Gérer le serveur ») et n’existe pas dans un MP ; Discord n’a pas de raccourci équivalent.
- [x] Commandes de Nex dans sa conversation : menu `/`, réponses riches (embeds, boutons, menus, fenêtres, pièces jointes) mises à jour sur place, hauteur suivie quand une réponse grandit, sans débordement. — **identique** au rendu dans un salon (J51a-ui).
- [ ] Une réponse éphémère reste affichée quand vous changez de salon ou de conversation puis revenez, jusqu’au rechargement. — **non fait** : dans rcord, une réponse éphémère vit dans la liste ouverte et disparaît dès que vous la quittez, dans les salons comme dans les MP (comportement antérieur à J51d-2) ; repris en section 11 pour J51e.
- [x] Nex en cours de démarrage ou absent (instance lancée sans Nex, Python manquant) : bandeau « Nex n’est pas joignable pour le moment », compositeur gardé, statut relu jusqu’au retour de Nex, sans rechargement. — **adapté à rcord** (Discord n’a pas de bot officiel local).
- [x] Aucune instance sans bot désigné n’affiche d’entrée Nex ni de 404 : `GET /official-bot` répond `user: null`. — **adapté à rcord**.
- [x] Un robot tiers ne reçoit jamais le badge OFFICIEL, ni l’entrée épinglée, ni les raccourcis d’en-tête ; ses messages privés restent en texte simple. — **adapté à rcord** (séparation stricte, J51d-1).
- [x] Contenu d’un robot affiché sans `{@html}` ni HTML interprété (Markdown du client, liens masqués confirmés). — **identique**.

## 5. Visite d’accueil

- [x] Trois cartes pour un compte neuf : présentation de rcord (serveurs, MP, voix), Nex (ouvrir la conversation, `/help`, `/config voir` sur un serveur que vous gérez, `/timer`, `/calc`, `/convert`), réglages (micro, thème, raccourcis). « Passer » et « Suivant », mémorisé par compte. — **adapté à rcord** : Discord présente l’application par une liste de tâches ; rcord garde sa visite courte, sans compagnon.
- [x] Sur téléphone, la visite tient dans l’écran et ne couvre pas le compositeur (défaut E-29 d’Echo corrigé). — **adapté à rcord**.
- [x] Sans bot officiel sur l’instance, la carte de Nex est remplacée par la carte des commandes intégrées. — **adapté à rcord**.
