import type { SoundId } from "../audio/soundManifest";

export function chessSound(san: string): SoundId {
  if (san.includes("#") || san.includes("+")) {
    return "chess.check";
  }
  if (san.includes("=")) {
    return "chess.promote";
  }
  if (san.startsWith("O-O")) {
    return "chess.castle";
  }
  return san.includes("x") ? "chess.capture" : "chess.move";
}
