export const MAC: boolean = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform ?? "");

export function shownKeys(text: string, mac: boolean = MAC): string {
  if (!mac) {
    return text;
  }
  const both = /\bCtrl\b/.test(text) && /\bWin\b/.test(text);
  return (both ? text : text.replace(/\bCtrl\b/g, "Cmd")).replace(/\bWin\b/g, "Cmd").replace(/\bAlt\b/g, "Option");
}
