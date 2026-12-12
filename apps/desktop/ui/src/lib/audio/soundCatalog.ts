import { SOUND_MANIFEST } from "./soundManifest";
import type { SoundId } from "./soundManifest";
import { soundCategory } from "./soundPrefs";
import type { SoundCategory } from "./soundPrefs";

export type { SoundId };

export const SOUND_IDS = Object.keys(SOUND_MANIFEST) as SoundId[];

export const SOUND_FORMATS = ["webm", "m4a"] as const;

export const SOUND_BYTES_MAX = 18_000;

export const CUSTOM_BYTES_MAX = 32_000;

export const LOOP_BYTES_MAX = 96_000;

export const LOOP_IDS: readonly SoundId[] = ["call.incoming", "call.outgoing"];

export function isSoundId(value: unknown): value is SoundId {
  return typeof value === "string" && Object.prototype.hasOwnProperty.call(SOUND_MANIFEST, value);
}

export const CATEGORY_LABELS: Readonly<Record<SoundCategory, { title: string; help: string }>> = {
  calls: { title: "Appels & Vocal", help: "Sonneries, entrées et sorties du vocal, micro, sourdine, partage d'écran et visionnage d'un partage." },
  chat: { title: "Notifications & Chat", help: "Messages, mentions, rappels, invitations et erreurs." },
  games: { title: "Mini-jeux", help: "Tous les effets des huit Activités de jeu." },
};

export const SOUND_LABELS: Readonly<Record<SoundId, string>> = {
  "call.incoming": "Sonnerie d'appel entrant",
  "call.outgoing": "Tonalité d'appel sortant",
  "call.connected": "Appel établi",
  "call.ended": "Fin d'appel",
  "voice.join_self": "Je rejoins un salon vocal",
  "voice.leave_self": "Je quitte un salon vocal",
  "voice.join_other": "Quelqu'un rejoint mon salon vocal",
  "voice.leave_other": "Quelqu'un quitte mon salon vocal",
  "voice.mute": "Micro coupé",
  "voice.unmute": "Micro rétabli",
  "voice.deafen": "Sourdine activée",
  "voice.undeafen": "Sourdine désactivée",
  "voice.ptt_on": "Appuyer-pour-parler : appui",
  "voice.ptt_off": "Appuyer-pour-parler : relâchement",
  "voice.moved": "Déplacé vers un autre salon vocal",
  "voice.disconnected": "Vocal déconnecté",
  "voice.whisper": "Quelqu'un me chuchote",
  "stream.start": "Partage d'écran lancé dans mon salon",
  "stream.stop": "Partage d'écran arrêté dans mon salon",
  "stream.watch_start": "Je commence à regarder un partage d'écran",
  "stream.watch_stop": "J'arrête de regarder un partage d'écran",
  "chat.message": "Nouveau message",
  "chat.mention": "Mention ou message privé prioritaire",
  "chat.vip": "Ami proche en « Ne pas déranger »",
  "chat.reminder": "Rappel arrivé à échéance",
  "chat.super_reaction": "Super Réaction reçue sur un message affiché",
  "ui.activity_invite": "Invitation ou lancement d'Activité",
  "ui.error": "Action impossible",
  "game.lobby_join": "Un joueur rejoint la table",
  "game.countdown_tick": "Compte à rebours",
  "game.start": "Début de partie",
  "game.timer_low": "Temps bientôt écoulé",
  "game.win": "Victoire",
  "game.lose": "Défaite",
  "game.draw": "Égalité",
  "game.podium": "Podium final",
  "game.your_turn": "À vous de jouer",
  "chess.move": "Échecs : coup joué",
  "chess.capture": "Échecs : prise",
  "chess.castle": "Échecs : roque",
  "chess.check": "Échecs : échec au roi",
  "chess.promote": "Échecs : promotion",
  "chess.premove": "Échecs : coup anticipé",
  "chess.illegal": "Échecs : coup refusé",
  "chess.offer": "Échecs : proposition de nulle ou de reprise",
  "chess.game_end": "Échecs : mat, pat ou chute du drapeau",
  "connect4.hover": "Puissance 4 : choix de la colonne",
  "connect4.drop": "Puissance 4 : jeton lâché",
  "connect4.win_line": "Puissance 4 : ligne gagnante",
  "connect4.round_end": "Puissance 4 : fin de manche",
  "connect4.full": "Puissance 4 : colonne pleine",
  "sketch.word_pick": "Sketch : mot choisi",
  "sketch.hint_reveal": "Sketch : lettre dévoilée",
  "sketch.warm": "Sketch : « Vous chauffez ! »",
  "sketch.found_self": "Sketch : j'ai trouvé le mot",
  "sketch.found_other": "Sketch : un joueur a trouvé",
  "sketch.round_clear": "Sketch : fin de manche",
  "sketch.react": "Sketch : réaction",
  "trivia.question": "Quiz : nouvelle question",
  "trivia.lock": "Quiz : réponse verrouillée",
  "trivia.correct": "Quiz : bonne réponse",
  "trivia.wrong": "Quiz : mauvaise réponse",
  "trivia.streak": "Quiz : série en cours",
  "trivia.leaderboard": "Quiz : classement",
  "poker.deal": "Poker : distribution",
  "poker.flip": "Poker : cartes retournées",
  "poker.check": "Poker : parole",
  "poker.chips": "Poker : mise",
  "poker.all_in": "Poker : tapis",
  "poker.fold": "Poker : se coucher",
  "poker.pot_win": "Poker : pot remporté",
  "poker.blinds_up": "Poker : hausse des blindes",
  "poker.eliminated": "Poker : joueur éliminé",
  "codenames.clue": "Mots Codés : nouvel indice",
  "codenames.mark": "Mots Codés : carte marquée",
  "codenames.ally": "Mots Codés : carte alliée",
  "codenames.neutral": "Mots Codés : témoin neutre",
  "codenames.enemy": "Mots Codés : carte adverse",
  "codenames.assassin": "Mots Codés : Assassin",
  "codenames.turn_end": "Mots Codés : fin de tour",
  "gartic.step_start": "Téléphone Arabe : nouvelle étape",
  "gartic.ready": "Téléphone Arabe : « Terminé »",
  "gartic.pass_book": "Téléphone Arabe : carnet passé",
  "gartic.album_next": "Téléphone Arabe : page de l'album",
  "gartic.react": "Téléphone Arabe : réaction",
  "petitbac.letter_spin": "Petit Bac : tirage de la lettre",
  "petitbac.letter_lock": "Petit Bac : lettre tirée",
  "petitbac.stop_alert": "Petit Bac : « Stop ! »",
  "petitbac.contest": "Petit Bac : contestation",
  "petitbac.vote": "Petit Bac : vote enregistré",
  "petitbac.round_score": "Petit Bac : scores de la manche",
};

export type GameKind = "connect4" | "chess" | "sketch" | "trivia" | "poker" | "codenames" | "gartic" | "petitbac";

export const GAME_SOUNDS: Readonly<Record<GameKind, readonly SoundId[]>> = {
  connect4: ["connect4.hover", "connect4.drop", "connect4.win_line", "connect4.round_end", "connect4.full"],
  chess: [
    "chess.move",
    "chess.capture",
    "chess.castle",
    "chess.check",
    "chess.promote",
    "chess.premove",
    "chess.illegal",
    "chess.offer",
    "chess.game_end",
  ],
  sketch: [
    "sketch.word_pick",
    "sketch.hint_reveal",
    "sketch.warm",
    "sketch.found_self",
    "sketch.found_other",
    "sketch.round_clear",
    "sketch.react",
  ],
  trivia: ["trivia.question", "trivia.lock", "trivia.correct", "trivia.wrong", "trivia.streak", "trivia.leaderboard"],
  poker: [
    "poker.deal",
    "poker.flip",
    "poker.check",
    "poker.chips",
    "poker.all_in",
    "poker.fold",
    "poker.pot_win",
    "poker.blinds_up",
    "poker.eliminated",
  ],
  codenames: [
    "codenames.clue",
    "codenames.mark",
    "codenames.ally",
    "codenames.neutral",
    "codenames.enemy",
    "codenames.assassin",
    "codenames.turn_end",
  ],
  gartic: ["gartic.step_start", "gartic.ready", "gartic.pass_book", "gartic.album_next", "gartic.react"],
  petitbac: [
    "petitbac.letter_spin",
    "petitbac.letter_lock",
    "petitbac.stop_alert",
    "petitbac.contest",
    "petitbac.vote",
    "petitbac.round_score",
  ],
};

export const COMMON_GAME_SOUNDS: readonly SoundId[] = [
  "game.lobby_join",
  "game.countdown_tick",
  "game.start",
  "game.timer_low",
  "game.win",
  "game.lose",
  "game.draw",
  "game.podium",
  "game.your_turn",
];

export const VOICE_SOUNDS: readonly SoundId[] = [
  "voice.leave_self",
  "voice.join_other",
  "voice.leave_other",
  "voice.mute",
  "voice.unmute",
  "voice.deafen",
  "voice.undeafen",
  "voice.ptt_on",
  "voice.ptt_off",
  "voice.moved",
  "voice.disconnected",
  "voice.whisper",
  "stream.start",
  "stream.stop",
  "stream.watch_start",
  "stream.watch_stop",
  "call.connected",
  "call.ended",
];

export function soundsOf(category: SoundCategory): SoundId[] {
  return SOUND_IDS.filter((id) => soundCategory(id) === category);
}
