# Parité — son du partage d’écran (J53c)

Fiche écrite avant le correctif. Référence : le « Go Live » de Discord et son option « Partager aussi le son de l’application ». Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`).

## Sources consultées

- Discord : `https://support.discord.com/hc/en-us/articles/360032665831` (Chrome : relancer le navigateur, lancer le son avant le partage), fils de la communauté `https://support.discord.com/hc/en-us/community/posts/30936320313239-Problems-with-screenshare-audio` et `https://support.discord.com/hc/en-us/community/posts/360049267611-Screen-Share-doesn-t-play-sound`.
- Guides tiers (non officiels, à prendre avec prudence) : `https://www.slashgear.com/1277732/discord-how-diagnose-fix-streaming-screen-sharing-sound-issues`, `https://alvarotrigo.com/blog/discord-screen-share-no-audio/` : son d’application sous Windows et macOS dans l’application, et dans Chrome ; partager l’application plutôt que l’écran ; une application lancée en administrateur peut refuser sa capture à un Discord qui ne l’est pas.
- Chrome : `https://developer.chrome.com/docs/web-platform/screen-sharing-controls` (`systemAudio`, défaut `"include"` ; Chrome propose le son avec les onglets et les fenêtres, pas avec les écrans), `https://groups.google.com/a/chromium.org/g/blink-dev/c/66dDyQoX3RI` (`windowAudio` : `exclude`, `system`, `window`, Chrome 141 sur ordinateur, pas sur toutes les plateformes).
- Échec `NotReadableError: Could not start audio source` sur le son système de Windows : `https://github.com/murtaza-nasir/speakr/issues/182` (Chrome 142 et Edge 144 sous Windows 11, micro et onglet fonctionnels, échec à l’étape « Partager l’audio du système »), `https://web.sdk.qcloud.com/trtc/webrtc/v5/doc/en/tutorial-16-basic-screencast.html` (certains postes Windows lèvent cette erreur en capturant le son système). Aucune source officielle de Chromium n’en donne la cause.

## Checklist

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 1 | Discord : case « Son » dans la fenêtre de Go Live | interrupteur « Partager l’audio » de la modale `Partage d’écran`, mémorisé | identique |
| 2 | Discord (application) : son de la seule application partagée | `rcord.exe` : son du seul processus de la fenêtre (boucle de processus WASAPI) ; écran entier : tout le son du système sauf celui de rcord, moteur WebView2 compris | identique |
| 3 | Discord (navigateur Chrome) : son d’un onglet, ou son du système | client web : son de l’onglet, son de la fenêtre si Chrome le propose (`windowAudio: "window"`), son du système avec l’écran | identique |
| 4 | Échec de la capture du son : message précis et remède | message dédié (« le navigateur a refusé la capture du son de cette source » depuis J55-HS-c ; `NotReadableError` a son propre message, lignes 10 à 14), boutons « Réessayer avec tout l’écran », « Réessayer avec un onglet » et « Passer en direct sans le son » ; plus jamais le message du micro ; le message disparaît dès que le remède réussit | adapté à rcord : Discord n’affiche qu’un message générique |
| 5 | Son demandé mais aucune piste reçue | bandeau discret, non bloquant, chez l’émetteur | adapté à rcord : Discord ne le signale pas |
| 6 | `rcord.exe` : son refusé par Windows (version trop ancienne, application lancée en administrateur, activation refusée) | cause rendue par la capture native et affichée dans le même bandeau ; le partage continue sans son, jamais avec un mélange qui contiendrait l’appel | adapté à rcord |
| 7 | Discord : volume du stream réglable par le spectateur, distinct du volume de la voix | curseur et bouton muet du son du stream dans la scène et le lecteur réduit (existants depuis J11), indépendants du volume de la personne | identique |
| 8 | Son du stream bloqué par la lecture automatique | bouton visible « Activer le son du stream » au lieu d’un silence | adapté à rcord : l’application Discord n’est pas soumise à cette règle |
| 9 | Son du stream envoyé à part de la voix, sans traitement vocal | piste et transceiver distincts du micro, Opus stéréo 96 kbit/s, sans annulation d’écho, réduction de bruit ni gain automatique ; routé par le SFU vers les seuls spectateurs qui regardent et écoutent | identique |

## J55-HS-c : expérience de l’erreur de capture du son

Lignes ajoutées par J55-HS-c, marquées après l’intégration et le scénario Chrome (`NotReadableError` simulé, 1440 × 900 et 390 × 844).

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 10 | Une erreur, un seul message | l’échec s’affiche une seule fois : dans la fenêtre de partage si elle est ouverte, sinon dans la bannière d’erreur | identique |
| 11 | `NotReadableError` avec le son (Windows bloque la capture) | message « Windows a bloqué le son de cette source… » et boutons « Réessayer avec une fenêtre », « Réessayer avec un onglet », « Passer en direct sans le son » ; second essai silencieux sans double message | adapté à rcord : Discord renvoie vers son centre d’aide |
| 12 | Pistes de dépannage | « Pistes sous Windows » repliables : sortie en stéréo 48 000 Hz, mode exclusif et son spatial désactivés, sortie « Stéréo » d’un casque Bluetooth | adapté à rcord : conseils tirés des sources de cette fiche |
| 13 | Diagnostic | `console.warn` du nom et du message de l’erreur (200 caractères au plus) | adapté à rcord : aide au support d’une instance auto-hébergée |
| 14 | Téléphone | alerte empilée dans le corps défilant de la fenêtre, pied et « Passer en direct » toujours visibles en 390 × 844 | identique |
