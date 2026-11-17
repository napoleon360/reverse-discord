import type { CustomEmoji, Guild, Id } from "./api";

export type EmojiQuery = { start: number; query: string };

export type GuildEmojis = { guild: Guild; emojis: CustomEmoji[] };

const QUERY_LOOKBEHIND = 34;
const NAME_CHARACTER = /[A-Za-z0-9_+-]/;
const WORD_CHARACTER = /[\p{L}\p{N}_]/u;
const MIN_QUERY = 2;

export function customToken(emoji: Pick<CustomEmoji, "id" | "name" | "animated">): string {
  return `<${emoji.animated ? "a" : ""}:${emoji.name}:${emoji.id}>`;
}

export function emojiQuery(text: string, caret: number): EmojiQuery | null {
  const floor = Math.max(caret - QUERY_LOOKBEHIND, 0);
  for (let index = caret - 1; index >= floor; index -= 1) {
    const character = text[index];
    if (character === ":") {
      const query = text.slice(index + 1, caret);
      const previous = text[index - 1];
      if (query.length < MIN_QUERY || (previous !== undefined && WORD_CHARACTER.test(previous))) {
        return null;
      }
      return { start: index, query };
    }
    if (!NAME_CHARACTER.test(character)) {
      return null;
    }
  }
  return null;
}

export function usableEmojis(
  emojis: Readonly<Record<Id, CustomEmoji[]>>,
  guilds: readonly Guild[],
  firstGuildId: Id | null,
): GuildEmojis[] {
  const listed = guilds
    .filter((guild) => (emojis[guild.id]?.length ?? 0) > 0)
    .map((guild) => ({ guild, emojis: emojis[guild.id] ?? [] }));
  return listed.sort(
    (left, right) =>
      Number(right.guild.id === firstGuildId) - Number(left.guild.id === firstGuildId),
  );
}

export function findCustom(groups: readonly GuildEmojis[], name: string): CustomEmoji | null {
  for (const group of groups) {
    const found = group.emojis.find((emoji) => emoji.name === name);
    if (found !== undefined) {
      return found;
    }
  }
  return null;
}

export function searchCustom(
  groups: readonly GuildEmojis[],
  query: string,
  limit: number,
): Array<{ emoji: CustomEmoji; guild: Guild }> {
  const needle = query.toLowerCase();
  const ranked: Array<{ rank: number; emoji: CustomEmoji; guild: Guild }> = [];
  for (const group of groups) {
    for (const emoji of group.emojis) {
      const name = emoji.name.toLowerCase();
      if (name.includes(needle)) {
        ranked.push({ rank: name.startsWith(needle) ? 0 : 1, emoji, guild: group.guild });
      }
    }
  }
  return ranked
    .sort((left, right) => left.rank - right.rank)
    .slice(0, limit)
    .map(({ emoji, guild }) => ({ emoji, guild }));
}
