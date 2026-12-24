# Parité — clips vidéo, Auto-Clips et éditeur de découpe (J61b)

Sources consultées avant le code, fiche marquée à la fin du jalon. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison), **non documenté** (la documentation officielle n’en dit rien, le choix est celui de rcord) ou **non fait** (avec la raison).

## Sources consultées

- Clips et Auto Clips, questions fréquentes : `https://support.discord.com/hc/en-us/articles/16861982215703-Clips-and-Auto-Clips-FAQ`. La page refuse la lecture automatique : son contenu a été lu par les extraits du moteur de recherche, pas en entier.
- Présentation d’Auto Clips : `https://discord.com/blog/introducing-auto-clips`, consultée de nouveau le 24 décembre 2026.
- Une ligne dont aucun extrait lu ne parle est marquée « non documenté », même si le comportement paraît évident.

## Points d’entrée

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 1 | Page Clips des paramètres utilisateur ; l’article dit qu’il n’y a « no complex setup », l’état de départ n’est écrit dans aucun extrait lu | Paramètres → Clips & Replay vocal → « Activer les clips » ; aussi dans le panneau « Clips vidéo » des activités du dock vocal | adapté à rcord : désactivé par défaut, l’utilisateur choisit |
| 2 | Raccourci d’enregistrement (combinaison par défaut non documentée) | « Enregistrer un clip », `Ctrl+Alt+C`, modifiable, global dans `rcord.exe` par les raccourcis personnalisés | adapté à rcord : une lettre exige Ctrl, Alt ou Win ; `F1` à `F24` et le pavé numérique restent permis seuls, règle commune à tous les raccourcis globaux |
| 3 | Bouton d’enregistrement en appel : aucun extrait lu ne le décrit | témoin du dock vocal (un clic enregistre), bouton du lecteur d’un partage regardé, bouton du panneau « Clips vidéo » | non documenté |
| 4 | Bibliothèque des clips (« Clips Home ») | « Clips récents » dans les paramètres et dans le panneau : six clips au plus, pour la session | adapté à rcord : rien n’est écrit sur le disque sans action, les clips non enregistrés s’effacent à la fermeture ou à la déconnexion |
| 5 | Partage depuis le bouton « + » du composeur | bouton « Envoyer… » de l’éditeur, avec recherche de salon ou de conversation | adapté à rcord : l’envoi part de l’éditeur ; pas d’entrée dans le menu « + » |
| 6 | Application de bureau Windows, accès anticipé Nitro | clip de son propre partage : `rcord.exe` sous Windows, pour une fenêtre isolée ; clip du partage de quelqu’un d’autre qui l’autorise : navigateur et `rcord.exe` ; pour tous | adapté à rcord : pas d’abonnement ; un navigateur ne dit pas ce que montre la source partagée, donc aucun clip ; demande WebCodecs, sinon l’interface dit que l’appareil ne sait pas faire de clip |

## Tampon et capture

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 7 | Les dernières secondes du jeu et des voix restent en mémoire locale (60 s pour Auto Clips) | 30, 45 ou 60 s, en mémoire, 64 Mio d’image au plus | adapté à rcord : durée réglable, mémoire bornée |
| 8 | Qualité de capture | 720p à 30 i/s, 1080p à 30 ou 60 i/s | non documenté |
| 9 | Indication claire quand les clips sont actifs dans l’appel | témoin rouge du dock vocal, ligne « Tampon de clips actif » sur la carte de votre partage et sous le partage que vous regardez (visible en plein écran et sur téléphone), panneau qui dit ce qui est gardé et pourquoi rien ne l’est | identique |
| 10 | Clip du partage de quelqu’un d’autre | possible seulement si l’auteur active « Autoriser les clips de mon partage », éteint par défaut, et si son partage est une fenêtre isolée | non documenté : aucune page ne décrit un tel accord |
| 11 | Image gardée : le jeu ; caméras et écran entier non décrits | seulement une fenêtre dont `rcord.exe` a vérifié qu’elle n’a aucun lien avec rcord, un navigateur, un moteur web ou un logiciel connu pour recopier un écran ; jamais une caméra, un écran entier ni un partage fait dans un navigateur, et l’interface dit pourquoi | adapté à rcord : personne n’est filmé sans son accord ; limites plus bas |
| 12 | Son du jeu | gardé avec l’image si c’est celui de la seule application partagée ; un partage dont le son peut contenir l’appel ne donne aucun clip | adapté à rcord : un son mêlé pourrait contenir une voix refusée |

## Accords

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 13 | Réglage de confidentialité pour la voix dans les clips des autres. Il porte deux noms selon la page : « Use my voice in others’ Clips » dans l’aide, « Allow my voice to be recorded in Clips » dans l’article. La voix des adolescents est exclue par défaut (premier nom et exclusion : extraits de la page d’aide rendus par le moteur de recherche ; second nom : article) | accord du Replay vocal, étendu aux clips et redemandé une fois ; réciproque : qui ne donne pas sa voix ne garde pas celle des autres | adapté à rcord : un seul accord pour les deux fonctions, éteint par défaut pour tout le monde, sans question d’âge |
| 14 | Le même réglage empêche la voix de déclencher Auto Clips | seules les voix accordées sont écoutées par le détecteur | identique |
| 15 | Retrait : ne vaut que pour les clips à venir, les clips enregistrés restent | la voix ou le partage disparaît aussi du tampon et des clips pas encore enregistrés ni envoyés ; une coupure de la connexion au vocal vaut retrait ; un accord redonné ne rend rien ; un fichier déjà enregistré ou envoyé reste | adapté à rcord : plus strict |
| 16 | Effet d’un retrait sur le tampon en cours, d’un départ, d’un déplacement | arrêt immédiat de l’écriture ; avant d’enregistrer ou d’envoyer un clip qui contient quelqu’un d’autre, le serveur doit confirmer chaque accord | non documenté |

## Auto-Clips

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 17 | Détection sur l’appareil des montées de voix | plusieurs voix ensemble, rires, montée soudaine, trois sensibilités ; aucune parole transcrite ni envoyée | identique |
| 18 | Événements de certains jeux (League of Legends, Rocket League, CS2, Dota 2) | aucun | non fait : demande une liaison avec chaque jeu, hors du jalon |
| 19 | Trois moments au plus par session | délai minimal entre deux propositions (30 s à 5 min) et six clips gardés au plus | adapté à rcord : limite réglable |
| 20 | Avis à l’utilisateur après une capture : aucun extrait lu ne le décrit | avis discret « Moment fort capturé — Éditer ? », rien n’est envoyé | non documenté |

## Éditeur et partage

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 21 | Découpe sur une bande de temps | vignettes, deux poignées, barre du niveau sonore, clavier complet (`I`, `O`, flèches, Maj, Espace) | identique, plus le niveau sonore et le clavier |
| 22 | Son du jeu et voix activables séparément | une case par piste : son du partage, votre voix, chaque voix accordée | identique, plus fin |
| 23 | Titre, enregistrement automatique des modifications | titre (100 caractères) et commentaire (500) envoyés avec le clip | adapté à rcord : le clip ne survit pas à la session, il n’y a rien à enregistrer d’avance |
| 24 | Suppression d’un clip : aucun extrait lu ne dit si elle est définitive | « Supprimer », avec confirmation, efface la mémoire du clip | non documenté |
| 25 | Le clip reste local tant qu’il n’est pas partagé | rien ne part sans « Envoyer le clip » | identique |
| 26 | Envoi dans une conversation chiffrée | fichier chiffré sur l’appareil avant l’envoi dans une conversation secrète | adapté à rcord : fonction propre à rcord |
| 27 | Enregistrement sur l’appareil, format, dossier | WebM (VP8 et Opus) par téléchargement, ou boîte d’enregistrement dans `rcord.exe` | non documenté |
| 28 | Taille maximale | celle des pièces jointes de l’instance ; le refus propose de raccourcir | non documenté |
| 29 | — | boucle GIF muette de 6 s au plus | initiative, à valider |
| 30 | Téléphone | panneau, éditeur et envoi utilisables à 390 px ; un téléphone ne partage pas son écran mais peut clipper un partage regardé qui l’autorise | adapté à rcord |

## Limites

rcord ne peut pas les voir, elles restent vraies après ce jalon :

- un programme qui affiche des pages web par un moteur inconnu de rcord, ou qui en ouvre une après le départ du partage ;
- une fenêtre qui recopie un écran par un programme inconnu de rcord : aperçu d’un logiciel de diffusion, bureau à distance, machine virtuelle, loupe ;
- un fichier déjà publié, relu dans un lecteur vidéo ;
- la voix des autres reprise par le micro de l’utilisateur ;
- un client modifié, ou une version de développement plus ancienne ;
- un retrait que le serveur reçoit après avoir confirmé l’export.
