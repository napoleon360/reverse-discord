# Conversations secrètes v3 : appareils, pré-clés et Double Ratchet (J59b)

Discord ne chiffre pas les messages texte de bout en bout. La référence fonctionnelle la plus proche est DAVE, le chiffrement de bout en bout des appels audio et vidéo : clés par appareil, codes de vérification, rotation des clés quand un participant arrive ou part. La fiche compare les conversations secrètes de rcord à ce modèle.

## Sources consultées (20 décembre 2026)

- Discord, « Meet DAVE: Discord’s New End-to-End Encryption for Audio & Video » : https://discord.com/blog/meet-dave-e2ee-for-audio-video
- Discord, « Every Voice and Video Call on Discord Is Now End-to-End Encrypted » : https://discord.com/blog/every-voice-and-video-call-on-discord-is-now-end-to-end-encrypted
- Discord, « Bringing DAVE to All Discord Platforms » : https://discord.com/blog/bringing-dave-to-all-discord-platforms
- Centre d’aide Discord, « End-to-End Encryption for Audio and Video » : https://support.discord.com/hc/en-us/articles/25968222946071-End-to-End-Encryption-for-Audio-and-Video (page refusée au robot de lecture, résumé lu dans les résultats de recherche)
- Documentation développeurs, « Voice Connections » (champ `max_dave_protocol_version`) : https://docs.discord.com/developers/topics/voice-connections

## Fiche de référence

### Points d’entrée

- [x] Détails de l’appel, onglet « Privacy », avec le « Voice Privacy Code » de l’appel.
- [x] Code de vérification par paire de participants (« Verification Code »), consultable pour chaque autre participant (clic droit, « View Verification Code », d’après le centre d’aide).
- [x] Réglage « Privacy & Safety > Encryption » pour des clés de vérification persistantes.
- [x] Cadenas vert dans l’en-tête de l’appel, aussi sur mobile en touchant le nom du salon.

### Sous-fonctions et options

- [x] Clés d’identité éphémères par défaut, régénérées à chaque appel ; clés persistantes en option, par appareil.
- [x] Une paire de clés par appareil, sans synchronisation des clés privées entre appareils.
- [x] Clés renouvelées à chaque arrivée ou départ (époque) : un arrivant ne déchiffre pas le passé, un partant ne déchiffre pas la suite.
- [x] Code de flux (« Stream Privacy Code ») pour chaque Go Live.
- [x] Repli en chiffrement de transport seul si un participant ne gère pas le chiffrement de bout en bout, signalé dans l’interface.
- [x] Protocole publié (livre blanc, bibliothèque `libdave`), audits externes.

### Réglages, permissions et visibilité

- [x] Les codes sont à comparer hors bande ; ils changent quand la liste des participants change.
- [x] Les messages texte de Discord ne sont pas chiffrés de bout en bout et restent soumis à la modération.

### Limites, états, mobile, interactions

- [x] Aucune limite publique de nombre d’appareils.
- [x] Même indicateur sur ordinateur et sur mobile.
- [x] Salons Stage hors du chiffrement de bout en bout.

## Correspondance dans rcord

| Ligne de la fiche | rcord | Marque |
| --- | --- | --- |
| Onglet « Privacy » des détails de l’appel | Bouton « Code de sécurité et appareils » du panneau de la conversation secrète : code, appareils des deux côtés, sauvegarde | adapté à rcord (conversation texte, pas d’appel) |
| Code de vérification par paire | Code de sécurité de 60 chiffres et 16 emojis, recalculé sur la clé d’échange et la clé de signature des deux comptes | adapté à rcord (même usage, comparaison hors bande ; le format exact du code de Discord n’a pas été trouvé dans les sources, et le code de rcord porte sur l’identité du compte plutôt que sur un appel) |
| « Privacy & Safety > Encryption » | Paramètres › « Chiffrement de bout en bout » : clé de cet appareil, clé de signature, vos appareils, phrase de récupération, sauvegarde et restauration | adapté à rcord (réglages propres aux conversations secrètes) |
| Cadenas vert | Cadenas et badge « Confidentialité persistante » dans le panneau, sur ordinateur comme à 390 × 844 | identique |
| Clés éphémères par défaut, persistantes en option | Identité persistante obligatoire (ECDSA P-256 pour signer, ECDH P-256 pour échanger) ; les clés de message, elles, changent à chaque message (Double Ratchet) | adapté à rcord (messagerie asynchrone : un correspondant hors ligne doit pouvoir recevoir) |
| Une paire de clés par appareil, sans synchronisation | Une clé ECDH par appareil, signée par la clé de signature dans une liste versionnée ; l’identité ne passe d’un appareil à l’autre que par la sauvegarde chiffrée | adapté à rcord (l’identité reste unique par compte pour le code de sécurité) |
| Un arrivant ne déchiffre pas le passé | Un nouvel appareil ne lit pas les messages v3 antérieurs à son ajout et l’explique : « Les messages antérieurs à cet appareil ne peuvent pas être déchiffrés ici. » ; il lit en revanche l’historique v1 et v2 avec l’identité restaurée | adapté à rcord (historique d’avant la confidentialité persistante gardé lisible, exigence du jalon) |
| Un partant ne déchiffre pas la suite | Un appareil retiré de la liste ne reçoit plus de clé ; ses sessions sont effacées chez les correspondants et ses nouveaux messages refusés ; s’il est ajouté de nouveau, il reçoit une nouvelle clé et les correspondants voient l’alerte « Nouvel appareil » | adapté à rcord (retrait souple : l’appareil retiré garde la clé de signature et peut se réinscrire ; l’exclure tout à fait demande une nouvelle identité, `SECURITY.md`) |
| Rotation des clés par époque | Rotation à chaque message et guérison après compromission (Double Ratchet) ; pré-clé signée renouvelée tous les 7 jours | adapté à rcord (rotation plus fréquente) |
| Code de flux par Go Live | Sans objet : pas d’appel dans une conversation secrète | adapté à rcord |
| Repli en transport seul, signalé | Aucun repli : sans paquet de clés valide pour un appareil destinataire, l’envoi est refusé avec un message clair | adapté à rcord (exigence du jalon : jamais de repli v2 silencieux) |
| Protocole publié, audits | Protocole décrit dans `docs/protocol/rest-api.md`, vecteurs JSON versionnés `docs/protocol/e2ee-v3-vectors.json` rejoués par les tests TypeScript et Rust ; pas d’audit externe | adapté à rcord (projet auto-hébergé, pas d’audit payant) |
| Codes à comparer hors bande, qui changent avec les participants | Code à comparer de vive voix ; il change quand une clé d’identité ou de signature change, et l’envoi est suspendu jusqu’à confirmation ; un appareil ajouté ou retiré lève une alerte qui reste après F5 jusqu’à « J’ai pris connaissance » | adapté à rcord (le code porte sur l’identité, les appareils ont leurs empreintes) |
| Messages texte non chiffrés | Les conversations secrètes chiffrent texte et fichiers de bout en bout | adapté à rcord (fonction propre à rcord) |
| Sans équivalent chez Discord : envoi d’un clip, d’un replay ou d’un tableau blanc dans une conversation chiffrée | Même voie que les clips : fichier et légende scellés sur l’appareil si la conversation est secrète, rien n’est envoyé si son état est inconnu | adapté à rcord (fonction propre à rcord) |
| Sans équivalent chez Discord : rappel posé sur un message chiffré | Rappel sans note dans une conversation secrète : la date et le message visé seulement, avec l’explication dans la fenêtre | adapté à rcord (la note est lue par le serveur) |
| Suggestions d’emojis pendant la frappe (R2) | Mêmes suggestions, sans l’image des emojis du serveur : la demander dirait au serveur ce qui est en train d’être écrit | adapté à rcord (raison : confidentialité) |
| Recherche de GIF pendant la frappe (R2) | Coupée dans une conversation secrète, avec l’explication ; les favoris et la bibliothèque restent, avec la limite dite dans le sélecteur | adapté à rcord (raison : confidentialité) |
| Le serveur change l’état d’une conversation (R2) | Un appareil se souvient des conversations qu’il a vues secrètes et les traite toujours comme telles, même si le serveur les annonce ordinaires | adapté à rcord (raison : confidentialité) |
| Aucune limite publique d’appareils | 5 appareils par compte, 30 pré-clés à usage unique (réapprovisionnées sous 10, numérotées et remises au hasard), 1 000 clés sautées par chaîne et 5 000 par session | adapté à rcord (bornes du serveur et du coffre local) |
| Même indicateur sur mobile | Même panneau, mêmes alertes à 390 × 844, vérifié en Chrome sans tête avec axe | identique |
| Stage hors chiffrement | Sans objet | adapté à rcord |
