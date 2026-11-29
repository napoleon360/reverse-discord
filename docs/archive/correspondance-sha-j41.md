# Correspondance des SHA après la réécriture de J41

Le 29 novembre 2026 (jalon J41), les messages des commits de `main` ont été réécrits pour retirer les lignes `Co-Authored-By` qui nommaient Claude ou `anthropic.com`. Les arbres, les auteurs, les committers et les dates sont inchangés, donc chaque commit a gardé son contenu exact mais reçu un nouveau SHA à partir du premier commit qui portait une telle ligne. Les cinq premiers commits de l’historique sont inchangés. Les SHA cités par la documentation suivie ont été remplacés par les nouveaux ; cette table sert à relire une référence ancienne (runs CI, `refs/pull/*` de GitHub, notes hors dépôt). Le commit du jalon J41 lui-même n’y figure pas.

| Ancien SHA | Nouveau SHA | Ligne retirée | Sujet |
| --- | --- | --- | --- |
| `a274303839df` | `792a36fceeed` | oui | feat: real-time gateway, voice signalling, SFU hardening and functional UI |
| `fb242d93bddb` | `d943ef6721e8` | non | feat(social): add database migrations, friends, DMs, reactions, roles and Svelte 5 UI |
| `09d05cd322f8` | `e712fa3dfc0d` | oui | docs: validate v2.0 specification decisions D1-D7 and record 174 passing tests |
| `fcffbb0ff822` | `810bb61b0a04` | oui | feat(j1): string snowflakes, everyone role, guild/channel management and gateway hardening |
| `6874f16b60b8` | `f0bd0b61d74e` | non | create folder: cahier des charges |
| `2d0dbdf348d7` | `6ea5dbb9e058` | oui | feat(j2): complete messaging with attachments, signed URLs, read states, mentions, DM parity and channel permissions UI |
| `d4effbd53d31` | `2fc55c85f1c9` | oui | feat(j3): integrate str0m WebRTC SFU (ICE-lite, DTLS-SRTP), audio devices, network stats and voice moderation |
| `5e6fcbc66556` | `49d23fef153f` | non | Etat Projet |
| `306da66ef690` | `f13ed9324885` | oui | feat(j4): relay simulcast screen share and camera through the str0m SFU with selective subscriptions, PLI/NACK/TWCC layer selection and STREAM permission |
| `167a5cef1d0e` | `18c04d24d5e8` | oui | feat(j5): add guild moderation (kick, ban with purge, timeouts, bulk delete, audit log, reports), account management and instance administration with backups, purge and admin CLI |
| `02d45a06abb5` | `a5d1aa3fc0b6` | oui | feat(j6): hash session tokens, add session management, TOTP two-factor login with backup codes and GDPR export, harden HTTP with CSP, CORS allow-list, trusted proxies, per-IP rate tiers and redacted logs, and write Raspberry Pi deployment files |
| `31ed18230e3b` | `a8ea33f7ae81` | oui | feat(j7): add per-user UI and notification preferences with DND, push-to-talk, keyboard shortcuts and command palette, offline message queue, light/dark themes with font scaling, mobile drawers and WCAG AA accessibility, and moderation/account/admin settings CLI commands |
| `206a5adc9550` | `3b2c047cd251` | oui | feat(j8): rewrite rcord-loadtest with REST, gateway fan-out, full-text search and SFU voice probes, add rcord-db Criterion bench, run Windows benchmarks and Chrome smoke test, and write benchmarks, final report and user/admin guides |
| `3c50a90e1045` | `b5f83ed1eb1f` | oui | feat(release): optimize FTS5 search under 200ms, complete partial items and fix CI audit |
| `e357dfcf2f53` | `a4847e87cdb8` | oui | feat(voice,ui): add a WebSocket media relay for tunnels and redesign the interface as Midnight Glass |
| `c1fb74c322ef` | `02424d02aae4` | oui | feat(j9): edge auth compatibility, pwa manifest, encrypted totp secrets, metrics auth and ui fixes |
| `28dd636b1344` | `efc091aa5d88` | oui | feat(j10): private 1-on-1 and group dm voice/video calls with ringing, screen share and relay support |
| `92bf6fd73a1c` | `dabfac7cefbe` | oui | feat(j11): 60fps screen share with audio, voice activity gate, UDP relay-to-SFU probe and soundboard |
| `cce07c48cf58` | `38da4991a257` | non | docs: archive J1-J9 and split state sheet to cut agent startup reading to ~110 KB |
| `3066a7d4a4f1` | `e3a42e03358e` | non | fix(deps): drop chrono (RUSTSEC) in favour of time, prune unused sqlx features |
| `957a3e0c6d4a` | `edc6d1c701e9` | oui | feat(j12): custom emojis, per-guild profiles, voice messages and themes |
| `678681e13d92` | `502e5e0e2ef2` | oui | feat(j13): dm search, drag-and-drop channels, polls and saved messages |
| `b2a1b09589ce` | `55749269c6b5` | non | feat(j14): Application de Bureau Windows, installer, opti RAM |
| `595dc37bcdf6` | `8446e86d9fdc` | oui | feat(j15): https-only transport, websocket origin check and security hardening |
| `ef7d577e272a` | `acb9ed5e1a6d` | oui | fix(j15): scope dependency audit to shipped targets and restore departed member profiles |
| `0b9f96924c39` | `2dae594f8a27` | oui | feat(j16): floating voice dock, server dropdown menu, fullscreen settings and advanced audio controls |
| `48abaa5dbbd1` | `3fdba8994f2c` | oui | feat(j17): real invite links, public preview, in-chat invite cards and rcord:// deep link |
| `00be189eedb2` | `038b2ceac054` | oui | feat(j18): server-side link previews, in-chat YouTube player and image lightbox |
| `abdfb0e98c82` | `215109346a29` | oui | feat(j19): context menus, channel topic, slowmode, voice user limit, category permission inheritance and message links |
| `f4262c844995` | `cf31ed61e55a` | oui | feat(j20): group dm management, social privacy, search filters, threads, guild events and enriched profiles |
| `f18b765d13cb` | `f835d6456790` | non | fix(ci): bump url for RUSTSEC-2026-0592, pin unmaintained scope and run cargo deny in its own job |
| `0ab411a0941f` | `766d41171381` | oui | feat(j21): native windows screen picker, role color fix and member list toggle |
| `f68e786dd50b` | `109e2874cd97` | oui | feat(j22): full soundfx suite and close friends dnd bypass |
| `b4258ca9d2d1` | `d2d6a27df19f` | oui | feat(j23): silent messages, disappearing messages, personal reminders and unified inbox |
| `273b56d4d5e8` | `17916daf6f5d` | oui | feat(j24): targeted voice whisper and anti-cheat-safe desktop voice overlay |
| `293eea0d707e` | `3462414225d1` | oui | feat(j25): rcord design system, full discord-like settings and sandboxed client-side css themes |
| `b40d87d3f58d` | `7bd11dfc7d3d` | non | docs(j25): update user guide, voice protocol and project state |
| `7717441a04b7` | `e95545882279` | oui | feat(j26): custom status, game and spotify gsmtc activity presence and auto game session profile |
| `493819e2637b` | `cb064b08c4e9` | oui | feat(j27): server folders, forum channels, timeout automod audit log and voice admin tools |
| `da028ea4a788` | `c6a27a2a7ab8` | oui | feat(j28): spoilers, code highlighting, saved notes channel, threads and events v2 and archive export |
| `5a145fc63401` | `1a2f158a1aeb` | oui | feat(j29): 60fps native capture optimization, multi-stream pip, smart audio agc and opt-in 30s voice replay |
| `1504fbfa694e` | `14b31a717bbf` | non | fix(j29): serialize voice replay consent updates to prevent stale opt-in |
| `7254a312314b` | `8bcac5a8ca2f` | oui | feat(j30): watch together sync, collaborative whiteboard and e2ee secret dms |
| `2c38753d3be2` | `3855966d3627` | oui | feat(j31): incoming webhooks, developer portal, bot accounts, slash commands and rich interactions |
| `4d5a113d316b` | `7f46bc49d77a` | oui | feat(j32): no-code server automations, typescript and python bot sdks and interactive developer docs |
| `9432a703b812` | `f5788400ed5d` | oui | fix(j32): guard automations tab for regular members and fix doc launch commands |
| `26b23b243579` | `ad04eef110b7` | non | project state |
| `d077f01f5fcc` | `2dc6241acc9e` | oui | feat(j33): official rcord system account, security alerts and echo ephemeral companion bot |
| `9994ec5bf6c9` | `100e826c85b0` | oui | fix(j33): explain refused direct messages and disabled ask with echo, cap only login notices |
| `ed1f4e4c5bb0` | `e8ac6a253c8b` | oui | feat(security,ui): harden auth and host-only admin lock, discord server modal, discover view and unified inputs |
| `399d3086aa59` | `9a0cc8cf9e6f` | oui | fix(j34): keep sessions on transient refresh failures, count login second-factor failures, relay token and mobile discover |
| `7bebd1439550` | `05b73da7471c` | non | change state |
| `529753cdc20b` | `e51343c76df3` | oui | feat(j34): dynamic timestamps, echo v2 commands and onboarding, interactive security alerts and admin health reports |
| `758d24fe9d25` | `d8d119a13ff1` | non | chore(J34): auto-commit leftover state files |
| `b86674e86d43` | `be25ecf559e1` | oui | feat(j35): stage channels, server json templates, github and rss integrations and mobile pwa polish |
| `209518e5f5f6` | `1407ad101f34` | non | chore(J35): auto-commit leftover state files |
| `974d420b06fe` | `69e09b7fc741` | oui | fix(ui): exact discord voice dock layout with exclusive side-anchored floating popovers |
| `5649a98ca6f7` | `9203db38ccb1` | oui | fix(ui): exact discord voice dock layout with exclusive side-anchored floating popovers |
| `d31568c12ce7` | `0a59865e5e7c` | non | docs(ui): record voice dock CI status in ETAT_PROJET.md |
| `48e2c2e278b9` | `0428d292bcd5` | oui | feat(j36): full discord-style profile modal, linked accounts, animated avatar/banner audit, friend nicknames and active now |
| `69f83334a931` | `46383ee46d29` | oui | feat(j36): full discord-style profile modal, linked accounts, animated avatar/banner audit, friend nicknames and active now |
| `9da48fb56dc1` | `7b39c4767406` | non | chore(J36): auto-commit leftover state files |
| `1f437a72a10a` | `7272e1b81466` | oui | feat(j37): chat v2 polish, quick reactions, forwarding, rich markdown, gifs/stickers, code preview and audio waveform |
| `58ba308fad2c` | `e8322e74c203` | oui | feat(j37): chat v2 polish, quick reactions, forwarding, rich markdown, gifs/stickers, code preview and audio waveform |
| `7afef9116372` | `982c8702b12d` | non | chore(J37): auto-commit leftover state files |
| `6a94bc60568c` | `23ef1f1b847d` | oui | feat(j38): discord-style channel polish, voice text chat and status, temp voice channels, role preview, screening and followed announcements |
| `a92e6e74311e` | `b566d3b46fd3` | oui | feat(j38): discord-style channel polish, voice text chat and status, temp voice channels, role preview, screening and followed announcements |
| `9d3dfc43f017` | `37e5dc0a53e2` | non | chore(J38): auto-commit leftover state files |
| `0cbc850d622f` | `6b39242ee138` | non | feat(j39): local noise suppression, voice quality stats, stream hover preview, webcam blur, custom keybinds and voice invite |
| `0fafc0b985d1` | `9303e4c1e3fb` | non | feat(j39): local noise suppression, voice quality stats, stream hover preview, webcam blur, custom keybinds and voice invite |
| `5846fec53211` | `447dacf355c6` | non | chore(J39): auto-commit leftover state files |
| `dae3421bd2fd` | `9b9a38679d35` | non | feat(j40): complete context menus, temporary mutes, unified inbox and ux comfort polish |
| `b8a2e5434ee1` | `f15a3c624f84` | non | feat(j40): complete context menus, temporary mutes, unified inbox and ux comfort polish |
| `a5c30d3a5129` | `15adbdb4ed7a` | non | chore(J40): auto-commit leftover state files |
| `ce324f185d5d` | `2457c771a155` | non | fix(bis):BUG-001 (libération du règlement au transfert de propriété)/BUG-002 (purge des registres mémoire et correction de la réécriture d'activité à la suppression de compte) |
| `5fde16fcedac` | `82e812973fb2` | non | release |
| `d7d3f9b84af4` | `d41b411fa93e` | non | chore: expand .gitignore for env, python venv and local caches |
| `bcf690e28650` | `dc777d95a755` | non | chore: stop tracking .claude directory |
