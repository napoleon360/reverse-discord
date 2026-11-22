export const WHISPER_BACK_LABEL = "Cliquer pour revenir à tous";

export function namesList(names: readonly string[]): string {
  const shown = names.length <= 3 ? [...names] : [...names.slice(0, 2), `${names.length - 2} autres`];
  if (shown.length <= 1) {
    return shown[0] ?? "";
  }
  return `${shown.slice(0, -1).join(", ")} et ${shown[shown.length - 1]}`;
}

export function whisperHeadline(names: readonly string[]): string {
  return names.length === 0 ? "Chuchotement" : `Chuchotement vers ${namesList(names)}`;
}

export function whisperMenuLabel(name: string, whispering: boolean): string {
  return whispering ? `Arrêter de chuchoter à ${name}` : `Chuchoter à ${name}`;
}
