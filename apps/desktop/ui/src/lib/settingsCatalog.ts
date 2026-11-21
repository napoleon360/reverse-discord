export type SettingsOption = { label: string; anchor?: string };

export type SettingsEntry = { id: string; label: string; options: readonly SettingsOption[] };

export type SettingsHit = { id: string; label: string; options: SettingsOption[] };

const HIT_OPTIONS_MAX = 6;

export function foldText(value: string): string {
  return value
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .trim();
}

function matches(text: string, words: readonly string[]): boolean {
  const folded = foldText(text);
  return words.every((word) => folded.includes(word));
}

export function searchSettings(entries: readonly SettingsEntry[], query: string): SettingsHit[] {
  const words = foldText(query).split(/\s+/).filter((word) => word !== "");
  if (words.length === 0) {
    return entries.map((entry) => ({ id: entry.id, label: entry.label, options: [] }));
  }
  const hits: SettingsHit[] = [];
  for (const entry of entries) {
    const options = entry.options.filter((option) => matches(`${entry.label} ${option.label}`, words));
    const named = matches(entry.label, words);
    if (named || options.length > 0) {
      hits.push({
        id: entry.id,
        label: entry.label,
        options: (named ? entry.options.filter((option) => matches(option.label, words)) : options).slice(
          0,
          HIT_OPTIONS_MAX,
        ),
      });
    }
  }
  return hits;
}
