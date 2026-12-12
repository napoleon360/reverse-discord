# Sons de rcord

Les sons de ce dossier ont trois origines.

- Enregistrements de Kenney (www.kenney.nl), publiés sous licence Creative Commons Zero 1.0 (CC0, domaine
  public) : https://creativecommons.org/publicdomain/zero/1.0/. Ils servent aux cartes, jetons, dés et pages
  des mini-jeux. La mention de Kenney n’est pas exigée par la licence ; rcord la fait quand même.
- Fichiers propres à rcord, rangés dans `tools/sounds/custom/` : vocal, partage d’écran, visionnage d’un
  partage et sonnerie d’appel. Ils ne viennent pas de Kenney et ne relèvent pas de sa licence CC0.
- Synthèse de `tools/sounds/dsp.py` (bulle sinusoïdale, maillet feutré, toc boisé, tonalité d’appel, pièce
  d’échecs en bois, accord de marimba) pour le chat, les notifications, l’interface, les alertes, les pièces
  d’échecs et les jingles des mini-jeux.

Traitement par `tools/sounds/build_sounds.py`, puis encodage en WebM Opus et en M4A AAC, contrôlés par ffprobe.

- Fichiers propres : décodés en stéréo à 48 kHz, seul le silence sous -70 dBFS est retiré aux extrémités, gain
  statique vers -18 LUFS (crête vraie sous -1 dBTP), fondus de 5 ms ; aucun filtre, aucun limiteur, aucune coupe
  de la queue. Opus 96 kbit/s et AAC 128 kbit/s.
- Synthèse : sinus amortis, passe-bas de Butterworth d’ordre 4 à 2 000 Hz (et 1 400 Hz pour les erreurs),
  fondamentales sous 1 400 Hz, -19 LUFS (-17 LUFS pour les jingles des jeux), crête vraie sous -1,5 dBTP ;
  centroïde spectral sous 1 350 Hz, moins de 5 % de l’énergie au-dessus de 3 000 Hz et bords sous -45 dBFS,
  refusés à la construction sinon.
- Pièces d’échecs : synthèse modale d’une pièce en bois lestée posée sur un échiquier en bois, sans enregistrement.
  Contact bois sur bois de 2 à 5 ms (impulsion unique filtrée entre 800 et 2 100 Hz), trois modes amortis (plateau
  de 190 à 240 Hz, cavité de 460 à 620 Hz, bois dur de 1 050 à 1 350 Hz) éteints en 30 à 65 ms, passe-bas à
  2 400 Hz ; accord de marimba doux après la promotion. Chaque impact sonne au niveau d’un coup : -19 LUFS pour
  le coup et la prise, -20 pour le roque, -21 pour le coup anticipé et -23 pour la promotion, la sonie d’un son
  court étant sa moyenne sur toute sa durée.
- Enregistrements Kenney : recoupés, filtrés, -16 LUFS, crête vraie sous -1,5 dBTP.

La sonie est mesurée selon BS.1770 (pondération K) sur la fenêtre momentanée de 400 ms la plus forte, ou sur
toute la durée d’un son plus court.

## Archives d’origine des enregistrements Kenney

| Pack | Page (licence CC0) | Archive | SHA-256 |
| --- | --- | --- | --- |
| Casino Audio 1.1 | https://opengameart.org/content/54-casino-sound-effects-cards-dice-chips | https://opengameart.org/sites/default/files/kenney_casino-audio.zip | `f36250766ac5bc378c13708ddf12a23a8e54a3251f8d482c7536e51b5dbafa18` |
| RPG Audio | https://opengameart.org/content/50-rpg-sound-effects | https://opengameart.org/sites/default/files/RPGsounds_Kenney.zip | `3ae398ad63e293f9c450bda22d5d81c3af69c74df66fc1400f33c012c0bbc231` |

## Fichiers propres

| Fichier | SHA-256 |
| --- | --- |
| `custom/join_vocal.m4a` | `c0094318911c245c1e1d2b5693b6bf0dd5a0a8de7318e2115a20a5098efb028f` |
| `custom/left_vocal.mp3` | `be09119dd850e192514967610e90e817ca50d3031e4f3a7b80ceff56076ca7ee` |
| `custom/mute_casque_vocal.mp3` | `6fd96fb82adf1122352a9a974795a04283d684061af8412867d2c2ee67685e10` |
| `custom/mute_vocal.mp3` | `2ac3b90e2fba919a5044ac72656f83afa27a12a5e290ad7de02717aeaa5cfafa` |
| `custom/sonnerie_call.mp3` | `3a28ffbc4e6d8ad22fd34adaf94fb1b932e09a32366f7b2e35a0b904bde4c175` |
| `custom/start_streamshare.mp3` | `0d1a79835b2260fb756792389fecb6e2bf636b097a53489f86cc8280a5f199bb` |
| `custom/start_watching_stream.mp3` | `86d5fd67975ee6a52c29096a357d4330820e6a4f609d316a66ab0f851d858540` |
| `custom/stop_streamshare.mp3` | `4757d5942b8a86f6fab4a7bf8e9b7a8ec4f73a02dfcd0889e23233c38181740a` |
| `custom/stop_watching_stream.mp3` | `8b338b28e47a7533e3177508f9af9f96b07e4dc28302012ec0f06369b6ab07bb` |
| `custom/unmute_casque_vocal.mp3` | `5adea6c26db4010bb347243618f4908da618713030edb5f20260b474c46f89d4` |
| `custom/unmute_vocal.mp3` | `c870d9a6da135b1e30b1cfc2fe588d279fa756c3ec49a871195fb64c482d2628` |

## Correspondance

| Son | Origine | Durée | Plafond |
| --- | --- | --- | --- |
| `call.connected` | synth/pair (C5, G5) | 206 ms | 450 ms |
| `call.ended` | synth/pair (E5, B4) | 226 ms | 450 ms |
| `call.incoming` | custom/sonnerie_call.mp3 | 4889 ms | 4950 ms |
| `call.outgoing` | synth/ringback (A4, C#5) | 2400 ms | 2600 ms |
| `chat.mention` | synth/pair (E5, A5) | 206 ms | 250 ms |
| `chat.message` | synth/bubble (260.0, 420.0, 0.08) | 86 ms | 250 ms |
| `chat.reminder` | synth/pair (E5, C5) | 246 ms | 450 ms |
| `chat.super_reaction` | synth/phrase (C5–E5–G5, 0.05, 0.3) | 306 ms | 450 ms |
| `chat.vip` | synth/phrase (A4–E5–A5, 0.07, 0.34) | 346 ms | 450 ms |
| `chess.capture` | synth/piece_capture | 84 ms | 450 ms |
| `chess.castle` | synth/piece_castle | 170 ms | 450 ms |
| `chess.check` | synth/pair (A4, E5) | 226 ms | 450 ms |
| `chess.game_end` | synth/arpeggio (C5–E5–G5–B5) | 956 ms | 1200 ms |
| `chess.illegal` | synth/soft_error (D4, A3) | 216 ms | 450 ms |
| `chess.move` | synth/piece_move | 60 ms | 450 ms |
| `chess.offer` | synth/pair (C5, D5) | 246 ms | 450 ms |
| `chess.premove` | synth/piece_premove | 46 ms | 450 ms |
| `chess.promote` | synth/piece_promote | 255 ms | 450 ms |
| `codenames.ally` | synth/pair (E5, B5) | 216 ms | 450 ms |
| `codenames.assassin` | synth/cadence (C5–A4–E4) | 926 ms | 1200 ms |
| `codenames.clue` | rpg/bookOpen.ogg | 157 ms | 450 ms |
| `codenames.enemy` | synth/soft_error (D4, A3) | 206 ms | 450 ms |
| `codenames.mark` | synth/bubble (265.0, 405.0, 0.055) | 61 ms | 250 ms |
| `codenames.neutral` | synth/single (A4) | 246 ms | 450 ms |
| `codenames.turn_end` | synth/pair (G5, D5) | 226 ms | 450 ms |
| `connect4.drop` | casino/chip-lay-2.ogg | 233 ms | 450 ms |
| `connect4.full` | synth/soft_error (E4, D4) | 206 ms | 450 ms |
| `connect4.hover` | synth/bubble (280.0, 400.0, 0.05) | 56 ms | 250 ms |
| `connect4.round_end` | synth/arpeggio (G4–C5–E5) | 856 ms | 1200 ms |
| `connect4.win_line` | synth/arpeggio (E5–G5–B5–C6) | 906 ms | 1200 ms |
| `game.countdown_tick` | synth/wood_tick | 45 ms | 250 ms |
| `game.draw` | synth/arpeggio (C5–G4–C5) | 806 ms | 1200 ms |
| `game.lobby_join` | synth/pair (G4, C5) | 206 ms | 450 ms |
| `game.lose` | synth/cadence (E5–C5–A4) | 906 ms | 1200 ms |
| `game.podium` | synth/arpeggio (C5–E5–G5–B5) | 986 ms | 1200 ms |
| `game.start` | synth/phrase (C5–E5–G5, 0.08, 0.38) | 386 ms | 450 ms |
| `game.timer_low` | synth/tick_tock | 165 ms | 250 ms |
| `game.win` | synth/arpeggio (C5–E5–G5–C6) | 946 ms | 1200 ms |
| `game.your_turn` | synth/pair (G4, D5) | 226 ms | 450 ms |
| `gartic.album_next` | rpg/bookFlip3.ogg | 260 ms | 450 ms |
| `gartic.pass_book` | rpg/bookFlip2.ogg | 402 ms | 450 ms |
| `gartic.react` | synth/bubble (285.0, 435.0, 0.055) | 61 ms | 450 ms |
| `gartic.ready` | synth/pair (G5, C6) | 226 ms | 450 ms |
| `gartic.step_start` | synth/pair (C5, E5) | 216 ms | 450 ms |
| `petitbac.contest` | synth/pair (D5, E5) | 226 ms | 450 ms |
| `petitbac.letter_lock` | synth/pair (G4, G5) | 226 ms | 450 ms |
| `petitbac.letter_spin` | casino/dice-throw-2.ogg | 323 ms | 450 ms |
| `petitbac.round_score` | synth/arpeggio (C5–E5–G5) | 856 ms | 1200 ms |
| `petitbac.stop_alert` | synth/phrase (G5–G5–C5, 0.11, 0.4) | 406 ms | 450 ms |
| `petitbac.vote` | synth/bubble (255.0, 395.0, 0.06) | 66 ms | 250 ms |
| `poker.all_in` | casino/chips-handle-4.ogg | 363 ms | 450 ms |
| `poker.blinds_up` | synth/pair (D5, A5) | 226 ms | 450 ms |
| `poker.check` | rpg/bookPlace2.ogg, rpg/bookPlace2.ogg | 318 ms | 450 ms |
| `poker.chips` | casino/chips-stack-1.ogg | 134 ms | 450 ms |
| `poker.deal` | casino/card-slide-4.ogg | 404 ms | 450 ms |
| `poker.eliminated` | synth/cadence (D5–A4–F4) | 906 ms | 1200 ms |
| `poker.flip` | casino/card-place-2.ogg | 279 ms | 450 ms |
| `poker.fold` | casino/cards-pack-take-out-1.ogg | 417 ms | 450 ms |
| `poker.pot_win` | synth/arpeggio (C5–E5–G5–B5) | 906 ms | 1200 ms |
| `sketch.found_other` | synth/pair (D5, G5) | 206 ms | 450 ms |
| `sketch.found_self` | synth/phrase (C5–E5–G5, 0.07, 0.36) | 366 ms | 450 ms |
| `sketch.hint_reveal` | synth/single (E5) | 266 ms | 450 ms |
| `sketch.react` | synth/bubble (250.0, 410.0, 0.055) | 61 ms | 450 ms |
| `sketch.round_clear` | synth/arpeggio (C5–G5–E5–C6) | 926 ms | 1200 ms |
| `sketch.warm` | synth/pair (G4, B4) | 206 ms | 450 ms |
| `sketch.word_pick` | synth/bubble (270.0, 430.0, 0.07) | 76 ms | 450 ms |
| `stream.start` | custom/start_streamshare.mp3 | 880 ms | 950 ms |
| `stream.stop` | custom/stop_streamshare.mp3 | 746 ms | 800 ms |
| `stream.watch_start` | custom/start_watching_stream.mp3 | 868 ms | 900 ms |
| `stream.watch_stop` | custom/stop_watching_stream.mp3 | 834 ms | 900 ms |
| `trivia.correct` | synth/pair (C5, G5) | 216 ms | 450 ms |
| `trivia.leaderboard` | synth/arpeggio (G4–C5–E5–G5) | 966 ms | 1200 ms |
| `trivia.lock` | synth/bubble (330.0, 200.0, 0.06) | 66 ms | 250 ms |
| `trivia.question` | synth/pair (A4, D5) | 226 ms | 450 ms |
| `trivia.streak` | synth/phrase (E5–G5–C6, 0.06, 0.34) | 346 ms | 450 ms |
| `trivia.wrong` | synth/soft_error (E4, C4) | 226 ms | 450 ms |
| `ui.activity_invite` | synth/phrase (C5–E5–G5, 0.065, 0.32) | 326 ms | 450 ms |
| `ui.error` | synth/soft_error (E4, C4) | 217 ms | 450 ms |
| `voice.deafen` | custom/mute_casque_vocal.mp3 | 1080 ms | 1150 ms |
| `voice.disconnected` | synth/phrase (A4–F4–D4, 0.09, 0.4) | 406 ms | 450 ms |
| `voice.join_other` | custom/join_vocal.m4a | 1475 ms | 1550 ms |
| `voice.join_self` | custom/join_vocal.m4a | 1475 ms | 1550 ms |
| `voice.leave_other` | custom/left_vocal.mp3 | 1080 ms | 1150 ms |
| `voice.leave_self` | custom/left_vocal.mp3 | 1080 ms | 1150 ms |
| `voice.moved` | synth/pair (D5, G5) | 226 ms | 450 ms |
| `voice.mute` | custom/mute_vocal.mp3 | 1053 ms | 1100 ms |
| `voice.ptt_off` | synth/bubble (320.0, 190.0, 0.06) | 66 ms | 250 ms |
| `voice.ptt_on` | synth/bubble (260.0, 420.0, 0.06) | 66 ms | 250 ms |
| `voice.undeafen` | custom/unmute_casque_vocal.mp3 | 833 ms | 900 ms |
| `voice.unmute` | custom/unmute_vocal.mp3 | 1080 ms | 1150 ms |
| `voice.whisper` | synth/single (A5) | 226 ms | 450 ms |
