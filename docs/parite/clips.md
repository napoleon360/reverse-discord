# Parité — clips vidéo, Auto-Clips et éditeur de découpe (J61b)

Sources consultées avant le code, fiche marquée à la fin du jalon. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison), **non documenté** (la documentation officielle n’en dit rien, le choix est celui de rcord) ou **non fait** (avec la raison).

## Sources consultées

- Clips et Auto Clips, questions fréquentes : `https://support.discord.com/hc/en-us/articles/16861982215703-Clips-and-Auto-Clips-FAQ`. La page refuse la lecture automatique : son contenu a été lu par les extraits du moteur de recherche, pas en entier.
- Présentation d’Auto Clips : `https://discord.com/blog/introducing-auto-clips`.

## Points d’entrée

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 1 | Activation dans les paramètres utilisateur, page Clips | Paramètres → Clips & Replay vocal → « Activer les clips » ; aussi dans le panneau « Clips vidéo » des activités du dock vocal | identique, désactivé par défaut |
| 2 | Raccourci d’enregistrement (combinaison par défaut non documentée) | « Enregistrer un clip », `Ctrl+Alt+C`, modifiable, global dans `rcord.exe` par les raccourcis personnalisés | adapté à rcord : une lettre exige Ctrl, Alt ou Win ; `F1` à `F24` et le pavé numérique restent permis seuls, règle commune à tous les raccourcis globaux |
| 3 | Bouton d’enregistrement en appel | témoin du dock vocal (un clic enregistre), bouton du lecteur d’un partage regardé, bouton du panneau « Clips vidéo » | identique |
| 4 | Bibliothèque des clips (« Clips Home ») | « Clips récents » dans les paramètres et dans le panneau : six clips au plus, pour la session | adapté à rcord : rien n’est écrit sur le disque sans action, les clips non enregistrés s’effacent à la fermeture ou à la déconnexion |
| 5 | Partage depuis le bouton « + » du composeur | bouton « Envoyer… » de l’éditeur, avec recherche de salon ou de conversation | adapté à rcord : l’envoi part de l’éditeur ; pas d’entrée dans le menu « + » |
| 6 | Application de bureau Windows, accès anticipé Nitro | navigateur et `rcord.exe`, pour tous | adapté à rcord : même client partout, pas d’abonnement ; demande WebCodecs, sinon l’interface dit que l’appareil ne sait pas faire de clip |

## Tampon et capture

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 7 | Les dernières secondes du jeu et des voix restent en mémoire locale (60 s pour Auto Clips) | 30, 45 ou 60 s, en mémoire, 64 Mio d’image au plus | adapté à rcord : durée réglable, mémoire bornée |
| 8 | Qualité de capture | 720p à 30 i/s, 1080p à 30 ou 60 i/s | non documenté |
| 9 | Indication claire quand les clips sont actifs dans l’appel | témoin rouge du dock vocal, ligne « Tampon de clips actif » sur la carte de votre partage et sous le partage que vous regardez (visible en plein écran et sur téléphone), panneau qui dit ce qui est gardé et pourquoi rien ne l’est | identique |
| 10 | Clip du partage de quelqu’un d’autre | possible seulement si l’auteur active « Autoriser les clips de mon partage », éteint par défaut | non documenté : aucune page ne décrit un tel accord |
| 11 | Caméras | jamais gardées ; l’écran entier se met en pause si la caméra ou le partage de quelqu’un d’autre peut y apparaître, aperçu d’un direct et clip ouvert compris | adapté à rcord : personne n’est filmé sans son accord |
| 12 | Son du jeu | gardé s’il est isolé (onglet, application, système sans rcord) ou si tout le salon a accordé sa voix ; sinon le clip le dit | adapté à rcord : un son mêlé pourrait contenir une voix refusée |

## Accords

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 13 | Réglage de confidentialité : autoriser ma voix dans les clips des autres | accord du Replay vocal, étendu aux clips et redemandé une fois ; réciproque : qui ne donne pas sa voix ne garde pas celle des autres | adapté à rcord : un seul accord pour les deux fonctions, éteint par défaut |
| 14 | Le même réglage empêche la voix de déclencher Auto Clips | seules les voix accordées sont écoutées par le détecteur | identique |
| 15 | Retrait : ne vaut que pour les clips à venir, les clips enregistrés restent | la voix ou le partage disparaît aussi du tampon et des clips pas encore envoyés ; un fichier déjà enregistré ou envoyé reste | adapté à rcord : plus strict |
| 16 | Effet d’un retrait sur le tampon en cours, d’un départ, d’un déplacement | arrêt immédiat de l’écriture, vérification refaite à l’export | non documenté |

## Auto-Clips

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 17 | Détection sur l’appareil des montées de voix | plusieurs voix ensemble, rires, montée soudaine, trois sensibilités ; aucune parole transcrite ni envoyée | identique |
| 18 | Événements de certains jeux (League of Legends, Rocket League, CS2, Dota 2) | aucun | non fait : demande une liaison avec chaque jeu, hors du jalon |
| 19 | Trois moments au plus par session | délai minimal entre deux propositions (30 s à 5 min) et six clips gardés au plus | adapté à rcord : limite réglable |
| 20 | Avis à l’utilisateur | avis discret « Moment fort capturé — Éditer ? », rien n’est envoyé | identique dans l’esprit |

## Éditeur et partage

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 21 | Découpe sur une bande de temps | vignettes, deux poignées, barre du niveau sonore, clavier complet (`I`, `O`, flèches, Maj, Espace) | identique, plus le niveau sonore et le clavier |
| 22 | Son du jeu et voix activables séparément | une case par piste : son du partage, votre voix, chaque voix accordée | identique, plus fin |
| 23 | Titre, enregistrement automatique des modifications | titre (100 caractères) et commentaire (500) envoyés avec le clip | adapté à rcord : le clip ne survit pas à la session, il n’y a rien à enregistrer d’avance |
| 24 | Suppression définitive | « Supprimer », avec confirmation, efface la mémoire du clip | identique |
| 25 | Le clip reste local tant qu’il n’est pas partagé | rien ne part sans « Envoyer le clip » | identique |
| 26 | Envoi dans une conversation chiffrée | fichier chiffré sur l’appareil avant l’envoi dans une conversation secrète | adapté à rcord : fonction propre à rcord |
| 27 | Enregistrement sur l’appareil, format, dossier | WebM (VP8 et Opus) par téléchargement, ou boîte d’enregistrement dans `rcord.exe` | non documenté |
| 28 | Taille maximale | celle des pièces jointes de l’instance ; le refus propose de raccourcir | non documenté |
| 29 | — | boucle GIF muette de 6 s au plus | initiative, à valider |
| 30 | Téléphone | panneau, éditeur et envoi utilisables à 390 px ; un téléphone ne partage pas son écran mais peut clipper un partage regardé qui l’autorise | adapté à rcord |
