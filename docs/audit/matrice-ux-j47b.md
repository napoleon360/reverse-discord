# Matrice de couverture UX/QA de rcord (J47b)

Inventaire Phase 0 établi depuis le code avant tout test :
- `apps/desktop/ui/src` : 193 composants Svelte, 23 onglets de paramètres utilisateur, 17 onglets de paramètres serveur, 12 blocs du panneau Admin, 15 sortes de menus contextuels ;
- `crates/rcord-server/src/api` : 171 chemins de routes.

Chaque statut résulte d'un test réel dans Chrome sans interface contre un vrai `rcord-server` (voir `audit-ux-j47b.md`, « Banc et méthode »).

| Statut | Sens |
|---|---|
| **OK** | Vérifié par une action exécutée et un relevé, rien à signaler |
| **BUG** | Défaut relié à `UX-xxx` |
| **PARTIEL** | Écran ouvert et contrôlé, parcours pas conclu (raison en note) |
| **IMPOSSIBLE EN HEADLESS** | Vrai `rcord.exe` ou vrai matériel requis |

## Synthèse chiffrée

| Statut | Lignes |
|---|---|
| OK | 88 |
| BUG | 44 |
| PARTIEL | 24 |
| IMPOSSIBLE EN HEADLESS | 3 |
| **Total** | **159** |

## Matrice

| Zone | Fonctionnalité / Composant | Statut | ID Bug(s) | Notes |
|---|---|---|---|---|
| 0. Socle | Écran de connexion et d'inscription (`LoginScreen`) | BUG | UX-024, UX-028 | Validation native, erreurs claires, axe sans violation, 3 tailles ; indice tutoyé et contradictoire |
| 0. Socle | Rail des serveurs (`ServerList`, `RailGuild`) | BUG | UX-012, UX-001 | `role="list"` sans `listitem` ; icône GIF jamais animée ; menu du clic droit complet |
| 0. Socle | Dossiers de serveurs (`RailFolder`, `FolderSettings`) | OK | | Dossier créé par glisser-déposer, menu (réglages, lu, dissoudre), réglages du dossier |
| 0. Socle | Liste des salons et en-tête | BUG | UX-025, UX-001 | Libellés de non-lus et mentions corrects ; « de le salon vocal » ; bannière fixe |
| 0. Socle | Modale du sujet (`ChannelTopicModal`) | OK | | Sujet et lien affichés, Échap |
| 0. Socle | Compositeur et liste des messages | BUG | UX-005, UX-009 | Inutilisable en 390 px ; sélecteur d'emoji hors ligne |
| 0. Socle | Liste des membres | OK | | Groupes, statut, survol animé, profil au clic, menu, mise à jour d'avatar en direct |
| 0. Socle | Barre utilisateur | BUG | UX-001, UX-027 | Avatar jamais animé ; pseudo tronqué |
| 0. Socle | Sélecteur de statut et statut personnalisé | OK | | Ne pas déranger et « En réunion » vus par Bob en direct, durée réglable (« Sans limite ») |
| 0. Socle | Bannière de reconnexion, toasts | OK | | Bannière hors ligne explicite, disparition au retour |
| 0. Socle | Palette de commandes, aide des raccourcis | OK | | Dialogue, focus piégé, Échap |
| 0. Socle | Visite d'accueil | BUG | UX-016 | −20→374 en 390 px (mesure stabilisée) ; « Passer » fonctionne |
| 0. Socle | Avis de confidentialité | OK | | Page depuis l'écran de connexion, Échap |
| 0. Socle | Menu contextuel du message | OK | | 15 entrées, suppression, expulsion et bannissement à confirmation |
| 0. Socle | Menu contextuel du membre | BUG | UX-013 | Modération pour la propriétaire, rien pour Bob ; curseur sous `role="menu"` |
| 0. Socle | Menu contextuel du salon et du serveur (rail) | OK | | Entrées selon les droits |
| 0. Socle | Menu du serveur (en-tête) | BUG | UX-015 | « Paramètres du serveur » offert à tous |
| 0. Socle | Menu contextuel des MP | OK | | Marquer lu, sourdine, fermer, exporter |
| 0. Socle | Menus de fil, d'invitation, de dossier, de note, de compte | PARTIEL | | Fil (ouvrir, exporter) et dossier OK ; clic droit sur une carte d'invitation, les notes et son avatar : aucun menu |
| 0. Socle | Accueil : amis, MP, Actifs maintenant | BUG | UX-008, UX-021 | 404 `e2ee-key` ; pas d'onglet « Bloqués » |
| 1. Compte | Inscription | OK | | Pseudo pris, mot de passe faible, champs vides, messages en français |
| 1. Compte | Connexion | OK | | Mauvais mot de passe, compte inconnu, 2FA |
| 1. Compte | Déconnexion, reconnexion | OK | | |
| 1. Compte | Expiration de session | PARTIEL | | Révocation à distance vérifiée ; expiration naturelle non provoquée |
| 1. Compte | Mon compte : pseudo, e-mail, mot de passe | OK | | Ni champ pseudo ni e-mail (identifiant immuable, pas d'e-mail) ; mot de passe : mauvais puis bon |
| 1. Compte | Mon compte : 2FA TOTP | OK | | QR, code faux, 8 codes, désactivation |
| 1. Compte | Mon compte : suppression du compte | OK | | Mot de passe exigé, connexion ensuite refusée |
| 1. Compte | Profils : nom, bio, pronoms, statut | OK | | Bio (HTML en texte) et pronoms vus par Bob dans le profil complet |
| 1. Compte | Profils : avatar et bannière | BUG | UX-001, UX-002 | Interface : aperçu animé, suppression OK ; voir section 2 |
| 1. Compte | Profils : profil par serveur | BUG | UX-001 | Surnom « Alice la proprio » vu par Bob (membres, messages) ; aperçu jamais animé |
| 1. Compte | Confidentialité & Messagerie | OK | | « Amis seulement » : MP de Carol refusé (403) |
| 1. Compte | Appareils | OK | | « 1 autre session déconnectée » |
| 1. Compte | Connexions vérifiées (grille, domaine) | OK | | 4 fournisseurs « Non configuré », `localhost` refusé, preuves TXT et `.well-known`, Échap |
| 1. Compte | Connexions : liaison OAuth et Steam réelle | PARTIEL | | Aucune clé de fournisseur sur le banc |
| 1. Compte | Données & Confidentialité (export) | OK | | « Export téléchargé » |
| 1. Compte | Apparence : 6 thèmes | OK | | Thème appliqué (capture Clair), 0 violation de contraste par thème sur la vue serveur |
| 1. Compte | Apparence : accent, densité, police | PARTIEL | | Accent appliqué aux jetons `--rcord-*`, police à 20 px ; densité non changée |
| 1. Compte | Personnalisation CSS, mode sans échec | OK | | `url()` réseau bloquée avec message, mode sans échec puis reprise |
| 1. Compte | Accessibilité | OK | | Contraste élevé gardé après F5, taille de police |
| 1. Compte | Voix & Vidéo | PARTIEL | | Seul l'interrupteur de test « M'entendre », non persistant par nature, a été basculé |
| 1. Compte | Chat | OK | | Aperçus de liens désactivés, gardés après F5 |
| 1. Compte | Notifications & sons | OK | | `PATCH` 200, gardé après F5 |
| 1. Compte | Raccourcis clavier | PARTIEL | | Aide Ctrl+/ vérifiée ; aucun raccourci édité |
| 1. Compte | Langue | OK | | English limité au menu des paramètres, comme l'écran l'annonce |
| 1. Compte | Mode Streamer | OK | | Activation, désactivation |
| 1. Compte | Bureau Windows et Serveur | IMPOSSIBLE EN HEADLESS | | Onglets propres à `rcord.exe` (absents en web) |
| 1. Compte | Avancé | OK | | Aucun défaut de rendu, axe, 3 tailles |
| 1. Compte | Confidentialité de l'activité | OK | | Lignes désactivées à 4,06:1, exemptées |
| 1. Compte | Jeux enregistrés | BUG | UX-014 | Sélecteur sans nom |
| 1. Compte | Overlay en jeu, Clips & Replay (réglages) | PARTIEL | | Clips activés et gardés après F5 ; overlay non modifié |
| 1. Compte | Recherche dans les paramètres, Échap, téléphone | BUG | UX-017 | Recherche, état vide, Échap OK ; deux zones défilantes en 390 px |
| 2. Médias | GIF animé en avatar | BUG | UX-001 | Stocké animé, aperçu animé ; affiché fixe presque partout |
| 2. Médias | GIF animé en bannière de profil | BUG | UX-001, UX-002 | 600×240 et 960×540 OK ; 1280×720 refusé |
| 2. Médias | GIF animé en icône et bannière de serveur et de groupe | BUG | UX-001 | Stockés animés, jamais rendus animés |
| 2. Médias | Rendu animé sur chaque surface | BUG | UX-001 | Tableau 2.1 du rapport |
| 2. Médias | PNG transparent, JPEG, WebP fixe et animé | OK | | Transparence gardée, JPEG en PNG, WebP animé en GIF de 20 images |
| 2. Médias | SVG piégé, faux PNG, GIF tronqué, fichier trop lourd | OK | | 400 en image de profil, téléchargement simple en pièce jointe, 11,5 Mo refusé |
| 2. Médias | Suppression d'avatar et de bannière | OK | | Initiales, propagées en direct chez Bob |
| 2. Médias | Statut personnalisé avec durée | OK | | Durée réglable, statut vu par Bob |
| 2. Médias | Emojis personnalisés | PARTIEL | | Emoji GIF créé par l'interface, affiché animé ; réaction personnalisée non aboutie |
| 3. Messagerie | Envoi, édition, suppression, réponse | OK | | Temps réel, « modifié », suppression à confirmation |
| 3. Messagerie | Réactions Unicode et détail | OK | | Compteur, réacteurs, Échap |
| 3. Messagerie | Épinglage, copie du lien | OK | | Tiroir des épingles, lien `/channels/g/c/m`, toast |
| 3. Messagerie | Markdown complet et mentions | OK | | Gras, italique, souligné, barré, code, bloc, citation, spoiler, lien, `@user`, `@role`, `#salon` |
| 3. Messagerie | XSS affiché en texte | OK | | Aucun `img`, `script` ni lien `javascript:` |
| 3. Messagerie | Pièces jointes : bouton, glisser-déposer, Ctrl+V, multi-fichiers | OK | | 5 fichiers, calque de dépôt, collage |
| 3. Messagerie | Visionneuse, lecteurs, téléchargement | OK | | Compteur, suivant, zoom, Échap (aussi en 390 px) ; `audio`, `video`, aperçu texte |
| 3. Messagerie | Messages vocaux | OK | | Enregistrement (micro factice), envoi, lecteur 0:02 chez Bob |
| 3. Messagerie | Rejet propre | OK | | « Fichier trop volumineux (10 Mio au maximum) » |
| 3. Messagerie | Fils | OK | | Création, message, archivage, liste |
| 3. Messagerie | Recherche | BUG | UX-026 | Résultat et saut OK ; suggestions doublées |
| 3. Messagerie | Signets | OK | | Ajout au survol, visible dans l'onglet Signets |
| 3. Messagerie | Rappels | BUG | UX-011 | Modale et rappel OK ; jeton brut dans la carte `/remind` |
| 3. Messagerie | Boîte de réception | BUG | UX-023 | Onglets Non lus, Mentions, Signets et rappels, « Tout marquer comme lu » (36 → 2, « Vous êtes à jour ») ; Markdown brut |
| 3. Messagerie | Temps réel Alice ↔ Bob | OK | | Messages, éditions, réactions, suppression, votes |
| 3. Messagerie | Persistance après F5 | BUG | UX-003 | Non-lus et mentions gardés ; serveur et salon actifs perdus |
| 3. Messagerie | Messages silencieux et éphémères | OK | | Badge silencieux, étiquette « 5 min » chez Bob |
| 4. Social | Amis : demande, refus, annulation, acceptation, retrait | BUG | UX-010, UX-021 | Parcours OK ; messages génériques ; retrait sans confirmation |
| 4. Social | Amis proches | OK | | Étoile et badge |
| 4. Social | Blocage, déblocage et effets | BUG | UX-018, UX-021, UX-022 | Envoi refusé et expliqué, appel refusé ; réaction possible = SEC-011 |
| 4. Social | MP 1-à-1 | OK | | Temps réel, badge d'accueil |
| 4. Social | MP de groupe | BUG | UX-001 | Création, renommage, icône, retrait, ajout, départ ; icône jamais animée |
| 4. Social | Conversations secrètes E2EE | PARTIEL | UX-008 | Clés, envoi, réception, copie serveur chiffrée, avertissement de changement de clé ; après la nouvelle clé de Bob, deux envois d'Alice absents de la base et non reçus (écran d'Alice non capturé) ; relecture après F5 non conclue |
| 4. Social | 404 `GET /users/@me/e2ee-key` | BUG | UX-008 | À chaque accueil |
| 5. Serveurs | Création de serveur | BUG | UX-019 | Création, double-clic sans doublon ; contrastes |
| 5. Serveurs | Création depuis un modèle | OK | | Modèle « gaming » : catégories et salons créés |
| 5. Serveurs | Vue d'ensemble | BUG | UX-001, UX-015 | Aperçus fixes ; contrôles actifs pour Bob |
| 5. Serveurs | Rôles | PARTIEL | | Création avec couleur et aperçu par rôle ; hiérarchie, permissions et icône de rôle non exercées |
| 5. Serveurs | Emojis | OK | | Envoi par l'onglet ; aucun envoi pour Bob |
| 5. Serveurs | Autocollants | OK | | Envoi par l'onglet, envoi par le sélecteur, reçu par Bob |
| 5. Serveurs | Soundboard | OK | | Son MP3 ajouté par l'onglet, badge de son vu par Bob |
| 5. Serveurs | Sécurité & AutoMod | PARTIEL | | Règle par mots-clés enregistrée et journalisée ; jamais déclenchée par un message |
| 5. Serveurs | Journal d'audit | PARTIEL | | Entrées datées (modération comprise), 2 filtres présents mais non appliqués |
| 5. Serveurs | Bannissements | OK | | Liste, débannissement, adhésion de nouveau possible |
| 5. Serveurs | Signalements | OK | | Signalement de Carol visible, statuts |
| 5. Serveurs | Membres | OK | | Recherche « bob » |
| 5. Serveurs | Invitations (onglet) | OK | | Révocation 7 → 6 |
| 5. Serveurs | Règlement (screening) | PARTIEL | | Règle et exigence enregistrées ; modale de l'arrivant non observée |
| 5. Serveurs | Webhooks & Bots | BUG | UX-006 | Création et URL OK ; 4 requêtes 403 et « missing permission » en anglais pour un membre sans droit |
| 5. Serveurs | Automatisations | OK | | Mot-clé « bonjourbot » : réponse reçue par Bob |
| 5. Serveurs | Export d'archives | OK | | « 9 messages exportés. » |
| 5. Serveurs | Mon profil de serveur | BUG | UX-001 | Aperçu jamais animé |
| 5. Serveurs | Quitter et supprimer le serveur | OK | | Suppression par l'interface (nom à saisir), départ de Bob à confirmation |
| 5. Serveurs | Catégories et salons | PARTIEL | | Création (nom de 84 caractères, forum, scène), sujet, mode lent réglé ; réorganisation, suppression de salon et catégorie non exercées |
| 5. Serveurs | Surcharges de permissions | PARTIEL | | Panneau et enregistrement (« Permissions enregistrées. ») OK ; effet sur Bob non constaté, deux tentatives non concluantes |
| 5. Serveurs | Bob (permissions limitées) | BUG | UX-015, UX-006 | Pas de menu de modération (OK) ; paramètres et contrôles actifs (403) |
| 5. Serveurs | Invitations : création, aperçu, utilisation, invalide | BUG | UX-007 | Expiration et limite, page anonyme, code invalide, adhésion OK ; erreur MIME du service worker sur `/invite/…` |
| 5. Serveurs | Modération : exclusion temporaire, expulsion, bannissement | OK | | Bannière chez la personne visée, compositeur désactivé, levée, confirmations, journal |
| 5. Serveurs | Purge par sélection multiple | OK | | 2 messages, dialogue de confirmation, supprimés chez Bob |
| 5. Serveurs | Vue Modérateur | BUG | UX-024 | Ouverte depuis le participant vocal ; « Seulement visible par toi » |
| 5. Serveurs | Aperçu par rôle | OK | | « Vous voyez le serveur en tant que Testeurs », sortie |
| 6. Découvrir | Vue Découvrir | BUG | UX-024 | Sections, catégories, recherche, état vide, « Effacer la recherche » ; tutoiement ; catégories au-delà du bord en 390 px (non tranché) |
| 6. Découvrir | Aperçu, rejoindre, ajouter un robot | PARTIEL | UX-024 | Publication refusée sans catégorie (« Choisis une catégorie… ») ; rien de découvrable, adhésion non exercée |
| 6. Développeur | Portail : application, robot, jeton, intents | BUG | UX-004 | Création, jeton une fois, 5 onglets ; réinitialisation sans confirmation |
| 6. Développeur | Documentation & Démarrage rapide | OK | | 4 sujets, bascule Python |
| 6. Robots | Commandes slash et réponses | OK | | `/ping`, panneau `/ticket` ; robot hors ligne signalé clairement |
| 6. Robots | Boutons, menus de sélection, modales (`BotModalDialog`) | PARTIEL | | Panneau à boutons obtenu une fois (robot en ligne) : clic sur « Ouvrir un ticket » sans modale en 8 s, sans relevé réseau ; ensuite le panneau n'a plus été obtenu ; robot hors ligne : message clair |
| 6. Echo | Commandes | BUG | UX-011 | 14 des 15 commandes vérifiées ; `/poll` sans carte relevée (sondage non vérifié par Echo) ; `/remind` brut |
| 6. Echo | Cartes, minuteurs après F5, AFK, IA désactivée | OK | | Minuteur et Pomodoro gardés ; AFK et retour ; IA désactivée par défaut |
| 7. Vocal | Rejoindre, quitter, micro, casque | OK | | Aussi en 390 px |
| 7. Vocal | Chat vocal | OK | | Compositeur « Envoyer un message dans #General » |
| 7. Vocal | Appels MP | PARTIEL | UX-022 | Bannière d'appel entrant vue ; appel accepté non conclu |
| 7. Vocal | Popover Connexion | BUG | UX-019 | Onglets, graphe, export JSON sans jeton ni IP, Échap ; pastille 3,93:1 |
| 7. Vocal | Menu du participant vocal | BUG | UX-013 | 24 entrées, vue du modérateur ; curseur sous `role="menu"` |
| 7. Vocal | Caméra, mode cinéma, plein écran | PARTIEL | | Barres masquées après ~3 s, entrée en plein écran ; sortie par Échap non concluante en CDP |
| 7. Vocal | Lecteur réduit | OK | | Salon texte, Accueil, Découvrir (1440 px) et Accueil (390 px) |
| 7. Vocal | Chuchotement | OK | | Bandeau « Chuchotement vers ux_bob » |
| 7. Vocal | Soundboard et sons d'interface | PARTIEL | | Son du Soundboard joué, badge chez Bob ; sons d'interface (sourdine, NPD, animations) non vérifiés |
| 7. Vocal | Partage d'écran réel, overlay natif | IMPOSSIBLE EN HEADLESS | | Bouton sans effet dans Chrome sans interface ; overlay du bureau |
| 8. Admin | Refus non-admin et admin sans 2FA | OK | | Bouton absent pour Alice, API 403, garde 2FA pour Carol |
| 8. Admin | Vue d'ensemble, réglages, confidentialité, annonces, IA locale, santé | BUG | UX-020, UX-024 | Statistiques, validation, sudo ; badge `aria-label` ; tutoiement |
| 8. Admin | Invitations d'inscription, sauvegarde, journal de sécurité | OK | | Code créé, sauvegarde sous sudo, journal |
| 8. Admin | Comptes et serveurs : recherche et listes | OK | | Recherche « ux_ », liste des serveurs et des signalements, 390 px |
| 8. Admin | Actions sur comptes et serveurs | PARTIEL | | Désactiver : connexion ensuite refusée en 403 ; « Fermer les sessions » : 403, sudo, puis « 0 session fermée. », effet invérifiable ; quota, mot de passe, suppression non exécutés |
| 9. Résilience | Hors-ligne, file d'envoi, reprise | BUG | UX-009 | Message en attente puis livré ; sélecteur d'emoji en erreur |
| 9. Résilience | Champs vides, textes longs, Unicode, XSS, double-clic | OK | | Compteur à −100, Unicode composé, XSS en texte, pas de doublon |
| 9. Accessibilité | Contraste dans les 6 thèmes | BUG | UX-019 | 0 violation par thème sur la vue serveur ; écarts ponctuels |
| 9. Accessibilité | Focus, piège et Échap sur les modales | OK | | 8 modales conformes en 1440 px, 6 fenêtres fermées par Échap en 390 px |
| 9. Accessibilité | Rôles ARIA | BUG | UX-012, UX-013, UX-014, UX-020 | |
| 9. Responsive | 390×844 | BUG | UX-005, UX-016, UX-017 | Pages ouvertes en 390 px ; panneau Admin, modales et visionneuse sans débordement |
| 9. Responsive | 1440×900 et 1280×720 | BUG | UX-027 | Aucun défilement horizontal ni double barre détectés |
| 10. Avancé | Multi-comptes | PARTIEL | | Ajout de Carol, bascule, retour à Alice ; déconnexion d'un seul compte non faite |
| 10. Avancé | Studio CSS, mode sans échec | OK | | |
| 10. Avancé | Mode Streamer | OK | | |
| 10. Avancé | Sondages | OK | | Création, vote de Bob, résultat en direct chez Alice |
| 10. Avancé | Autocollants et sélecteur GIF | OK | | Autocollant envoyé et reçu ; GIF : état vide explicite, aucun fournisseur |
| 10. Avancé | Transfert de message | OK | | Message transféré reçu dans le MP ; la modale reste ouverte après l'envoi |
| 10. Avancé | Aperçus de liens, lecteur YouTube | OK | | Carte YouTube avec bouton de lecture |
| 10. Avancé | Scènes | OK | | Orateur, main levée, acceptation |
| 10. Avancé | Forums, salons vocaux temporaires | OK | | Forum avec post ; « Rejoindre pour créer » crée « Vocal de ux_bob », supprimé au départ |
| 10. Avancé | Écran de règlement, annonces suivies, flux RSS | PARTIEL | | Annonces suivies et flux RSS OK ; modale de l'arrivant non observée |
| 10. Avancé | Modèles de serveur | OK | | Voir Création depuis un modèle |
| 10. Avancé | Signalements | OK | | Signalement envoyé et reçu par les modérateurs |
| 10. Avancé | Tableau blanc en salon et en MP | OK | | Depuis Activités en vocal, trait dessiné, vu par Bob ; bouton absent de l'en-tête du MP |
| 10. Avancé | Aperçus de stream, Replay vocal | PARTIEL | | Panneau Replay ouvert ; carte d'aperçu non apparue au survol |
| 10. Avancé | Événements | OK | | Création, carte avec Intéressé, Démarrer, Annuler, Supprimer |
| 10. Avancé | Watch Together | OK | | Lancé par Alice (hôte, lecture) ; Bob voit « Vidéo en cours dans ce salon » |
| 10. Avancé | Notifications système natives | IMPOSSIBLE EN HEADLESS | | Notifications Windows de `rcord.exe` |
| API | Routes REST utilisateur (171 chemins) | BUG | UX-006, UX-008, UX-018 | Toutes les réponses ≥ 400 relevées sont expliquées dans le rapport |
