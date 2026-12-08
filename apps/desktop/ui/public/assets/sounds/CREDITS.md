# Sons de rcord

Tous les sons de ce dossier sont dérivés d’enregistrements de Kenney (www.kenney.nl), publiés sous licence
Creative Commons Zero 1.0 (CC0, domaine public) : https://creativecommons.org/publicdomain/zero/1.0/.
Aucun son ne provient d’un générateur ni d’une banque à licence restrictive. La mention de Kenney n’est pas
exigée par la licence ; rcord la fait quand même.

Chaque son est recoupé, filtré, normalisé (-18 LUFS pour l’interface, la voix et les notifications, -16 LUFS
pour les mini-jeux, crête à -1,5 dBTP) puis encodé en WebM Opus et en M4A AAC par `tools/sounds/build_sounds.py`.

## Archives d’origine

| Pack | Page (licence CC0) | Archive | SHA-256 |
| --- | --- | --- | --- |
| Casino Audio 1.1 | https://opengameart.org/content/54-casino-sound-effects-cards-dice-chips | https://opengameart.org/sites/default/files/kenney_casino-audio.zip | `f36250766ac5bc378c13708ddf12a23a8e54a3251f8d482c7536e51b5dbafa18` |
| Interface Sounds 1.0 | https://opengameart.org/content/interface-sounds | https://opengameart.org/sites/default/files/kenney_interfaceSounds.zip | `f2193d072726d6758a5f7871b2dcc54dcce0d5c35c6f0a62f92549b327c81232` |
| Short Jingles | https://opengameart.org/content/85-short-music-jingles | https://opengameart.org/sites/default/files/jingleSounds_Kenney.zip | `be324b6cf26e35c95c2a344569a2470512819d0246cc81328bef3499de3682e5` |
| RPG Audio | https://opengameart.org/content/50-rpg-sound-effects | https://opengameart.org/sites/default/files/RPGsounds_Kenney.zip | `3ae398ad63e293f9c450bda22d5d81c3af69c74df66fc1400f33c012c0bbc231` |

## Correspondance

| Son | Fichiers source | Durée | Plafond |
| --- | --- | --- | --- |
| `call.connected` | interface/confirmation_001.ogg | 296 ms | 450 ms |
| `call.ended` | interface/minimize_003.ogg | 218 ms | 450 ms |
| `call.incoming` | interface/glass_004.ogg, interface/glass_004.ogg | 1125 ms | 2600 ms |
| `call.outgoing` | interface/glass_001.ogg, interface/glass_001.ogg | 700 ms | 2600 ms |
| `chat.mention` | interface/glass_002.ogg | 110 ms | 250 ms |
| `chat.message` | interface/pluck_001.ogg | 106 ms | 250 ms |
| `chat.reminder` | interface/question_003.ogg | 336 ms | 450 ms |
| `chat.vip` | interface/glass_001.ogg | 261 ms | 450 ms |
| `chess.capture` | rpg/bookPlace1.ogg, casino/chips-collide-2.ogg | 189 ms | 450 ms |
| `chess.castle` | rpg/bookPlace3.ogg, rpg/bookPlace2.ogg | 324 ms | 450 ms |
| `chess.check` | interface/bong_001.ogg | 120 ms | 450 ms |
| `chess.game_end` | jingles/jingles_STEEL13.ogg | 1059 ms | 1200 ms |
| `chess.illegal` | interface/error_004.ogg | 111 ms | 450 ms |
| `chess.move` | rpg/bookPlace3.ogg | 180 ms | 450 ms |
| `chess.offer` | interface/question_004.ogg | 339 ms | 450 ms |
| `chess.premove` | rpg/bookPlace2.ogg | 177 ms | 450 ms |
| `chess.promote` | jingles/jingles_HIT00.ogg | 256 ms | 450 ms |
| `codenames.ally` | interface/maximize_001.ogg | 262 ms | 450 ms |
| `codenames.assassin` | jingles/jingles_STEEL16.ogg | 915 ms | 1200 ms |
| `codenames.clue` | rpg/bookOpen.ogg | 157 ms | 450 ms |
| `codenames.enemy` | interface/error_001.ogg | 168 ms | 450 ms |
| `codenames.mark` | interface/select_008.ogg | 61 ms | 250 ms |
| `codenames.neutral` | interface/drop_004.ogg | 143 ms | 450 ms |
| `codenames.turn_end` | interface/switch_003.ogg | 235 ms | 450 ms |
| `connect4.drop` | casino/chip-lay-2.ogg | 233 ms | 450 ms |
| `connect4.full` | interface/minimize_004.ogg | 413 ms | 450 ms |
| `connect4.hover` | interface/click_001.ogg | 38 ms | 250 ms |
| `connect4.round_end` | jingles/jingles_NES13.ogg | 1022 ms | 1200 ms |
| `connect4.win_line` | jingles/jingles_NES12.ogg | 804 ms | 1200 ms |
| `game.countdown_tick` | interface/tick_004.ogg | 61 ms | 250 ms |
| `game.draw` | jingles/jingles_PIZZA03.ogg | 1144 ms | 1200 ms |
| `game.lobby_join` | interface/maximize_007.ogg | 189 ms | 450 ms |
| `game.lose` | jingles/jingles_PIZZA01.ogg | 993 ms | 1200 ms |
| `game.podium` | jingles/jingles_STEEL15.ogg | 951 ms | 1200 ms |
| `game.start` | jingles/jingles_SAX16.ogg | 386 ms | 450 ms |
| `game.timer_low` | interface/tick_002.ogg, interface/tick_002.ogg | 142 ms | 250 ms |
| `game.win` | jingles/jingles_PIZZA02.ogg | 952 ms | 1200 ms |
| `game.your_turn` | jingles/jingles_SAX04.ogg | 383 ms | 450 ms |
| `gartic.album_next` | rpg/bookFlip3.ogg | 260 ms | 450 ms |
| `gartic.pass_book` | rpg/bookFlip2.ogg | 402 ms | 450 ms |
| `gartic.react` | interface/drop_003.ogg | 108 ms | 450 ms |
| `gartic.ready` | jingles/jingles_HIT13.ogg | 261 ms | 450 ms |
| `gartic.step_start` | interface/open_003.ogg | 317 ms | 450 ms |
| `petitbac.contest` | interface/scratch_002.ogg | 139 ms | 450 ms |
| `petitbac.letter_lock` | interface/back_002.ogg | 87 ms | 450 ms |
| `petitbac.letter_spin` | casino/dice-throw-2.ogg | 323 ms | 450 ms |
| `petitbac.round_score` | jingles/jingles_PIZZA12.ogg | 998 ms | 1200 ms |
| `petitbac.stop_alert` | jingles/jingles_NES10.ogg | 340 ms | 450 ms |
| `petitbac.vote` | interface/back_001.ogg | 67 ms | 250 ms |
| `poker.all_in` | casino/chips-handle-4.ogg | 363 ms | 450 ms |
| `poker.blinds_up` | interface/maximize_004.ogg | 406 ms | 450 ms |
| `poker.check` | rpg/bookPlace2.ogg, rpg/bookPlace2.ogg | 318 ms | 450 ms |
| `poker.chips` | casino/chips-stack-1.ogg | 134 ms | 450 ms |
| `poker.deal` | casino/card-slide-4.ogg | 404 ms | 450 ms |
| `poker.eliminated` | jingles/jingles_SAX01.ogg | 849 ms | 1200 ms |
| `poker.flip` | casino/card-place-2.ogg | 279 ms | 450 ms |
| `poker.fold` | casino/cards-pack-take-out-1.ogg | 417 ms | 450 ms |
| `poker.pot_win` | casino/chips-handle-5.ogg | 840 ms | 1200 ms |
| `sketch.found_other` | jingles/jingles_SAX08.ogg | 386 ms | 450 ms |
| `sketch.found_self` | jingles/jingles_NES14.ogg | 342 ms | 450 ms |
| `sketch.hint_reveal` | interface/maximize_002.ogg | 262 ms | 450 ms |
| `sketch.react` | interface/drop_001.ogg | 72 ms | 450 ms |
| `sketch.round_clear` | jingles/jingles_PIZZA15.ogg | 803 ms | 1200 ms |
| `sketch.warm` | interface/pluck_002.ogg | 136 ms | 450 ms |
| `sketch.word_pick` | interface/select_003.ogg | 223 ms | 450 ms |
| `stream.start` | interface/open_002.ogg | 317 ms | 450 ms |
| `stream.stop` | interface/close_002.ogg | 320 ms | 450 ms |
| `trivia.correct` | jingles/jingles_HIT12.ogg | 257 ms | 450 ms |
| `trivia.leaderboard` | jingles/jingles_STEEL10.ogg | 915 ms | 1200 ms |
| `trivia.lock` | interface/select_007.ogg | 64 ms | 250 ms |
| `trivia.question` | interface/question_002.ogg | 339 ms | 450 ms |
| `trivia.streak` | jingles/jingles_HIT08.ogg | 259 ms | 450 ms |
| `trivia.wrong` | interface/error_002.ogg | 172 ms | 450 ms |
| `ui.activity_invite` | interface/confirmation_003.ogg | 328 ms | 450 ms |
| `ui.error` | interface/error_008.ogg | 146 ms | 450 ms |
| `voice.deafen` | interface/toggle_003.ogg | 143 ms | 250 ms |
| `voice.disconnected` | interface/close_004.ogg | 329 ms | 450 ms |
| `voice.join_other` | interface/maximize_009.ogg | 201 ms | 450 ms |
| `voice.join_self` | interface/maximize_008.ogg | 225 ms | 450 ms |
| `voice.leave_other` | interface/minimize_009.ogg | 189 ms | 450 ms |
| `voice.leave_self` | interface/minimize_008.ogg | 215 ms | 450 ms |
| `voice.moved` | interface/drop_002.ogg | 106 ms | 450 ms |
| `voice.mute` | interface/toggle_002.ogg | 117 ms | 250 ms |
| `voice.ptt_off` | interface/select_002.ogg | 51 ms | 250 ms |
| `voice.ptt_on` | interface/select_001.ogg | 47 ms | 250 ms |
| `voice.undeafen` | interface/toggle_004.ogg | 77 ms | 250 ms |
| `voice.unmute` | interface/toggle_001.ogg | 117 ms | 250 ms |
| `voice.whisper` | interface/glass_005.ogg | 90 ms | 450 ms |
