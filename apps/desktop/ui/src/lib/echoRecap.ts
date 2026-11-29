export type RecapMessage = {
  id: string;
  authorId: string;
  authorName: string;
  content: string;
  at: number;
  pinned: boolean;
  reactions: number;
  attachments: number;
  poll: boolean;
  mentionsMe: boolean;
  bot: boolean;
};

export type RecapPerson = { id: string; name: string; count: number };

export type RecapQuote = { messageId: string; author: string; excerpt: string };

export type RecapLink = { url: string; host: string; messageId: string; author: string };

export type RecapSummary = {
  count: number;
  from: number | null;
  to: number | null;
  participants: RecapPerson[];
  others: number;
  links: RecapLink[];
  questions: RecapQuote[];
  pinned: RecapQuote[];
  reacted: (RecapQuote & { reactions: number })[];
  mentions: RecapQuote[];
  attachments: number;
  polls: number;
};

export const RECAP_TOP = 5;
export const RECAP_EXCERPT = 90;

const URL_PATTERN = /https?:\/\/[^\s<>"'`]+/gi;
const TRAILING = /[.,;:!?)\]}»]+$/;

function flat(text: string): string {
  return text.replace(/\s+/g, " ").trim();
}

export function recapExcerpt(text: string, max = RECAP_EXCERPT): string {
  const cleaned = flat(text.replace(/<(@[!&]?|#)\d{1,20}>/g, "@…").replace(/<t:(-?\d{1,13})(?::[tTdDfFR])?>/g, "(date)"));
  const characters = [...cleaned];
  return characters.length <= max ? cleaned : `${characters.slice(0, max - 1).join("")}…`;
}

function linksIn(content: string): string[] {
  return [...content.matchAll(URL_PATTERN)].map((found) => found[0].replace(TRAILING, ""));
}

function hostOf(url: string): string {
  try {
    return new URL(url).host;
  } catch {
    return url;
  }
}

export function asksQuestion(content: string): boolean {
  const text = flat(content.replace(URL_PATTERN, " ").replace(/`[^`]*`/g, " "));
  return [...text].length >= 6 && /[?？]/.test(text);
}

export function summarize(messages: readonly RecapMessage[]): RecapSummary {
  const ordered = [...messages].sort((a, b) => a.at - b.at);
  const people = new Map<string, RecapPerson>();
  const links: RecapLink[] = [];
  const seenLinks = new Set<string>();
  const questions: RecapQuote[] = [];
  const pinned: RecapQuote[] = [];
  const reacted: (RecapQuote & { reactions: number })[] = [];
  const mentions: RecapQuote[] = [];
  let attachments = 0;
  let polls = 0;
  for (const message of ordered) {
    const person = people.get(message.authorId) ?? { id: message.authorId, name: message.authorName, count: 0 };
    person.count += 1;
    people.set(message.authorId, person);
    const quote: RecapQuote = { messageId: message.id, author: message.authorName, excerpt: recapExcerpt(message.content) };
    for (const url of linksIn(message.content)) {
      if (!seenLinks.has(url) && links.length < RECAP_TOP) {
        seenLinks.add(url);
        links.push({ url, host: hostOf(url), messageId: message.id, author: message.authorName });
      }
    }
    if (!message.bot && asksQuestion(message.content)) {
      questions.push(quote);
    }
    if (message.pinned) {
      pinned.push(quote);
    }
    if (message.reactions >= 2) {
      reacted.push({ ...quote, reactions: message.reactions });
    }
    if (message.mentionsMe) {
      mentions.push(quote);
    }
    attachments += message.attachments;
    polls += message.poll ? 1 : 0;
  }
  const ranked = [...people.values()].sort((a, b) => b.count - a.count || a.name.localeCompare(b.name));
  reacted.sort((a, b) => b.reactions - a.reactions);
  return {
    count: ordered.length,
    from: ordered[0]?.at ?? null,
    to: ordered.at(-1)?.at ?? null,
    participants: ranked.slice(0, RECAP_TOP),
    others: Math.max(0, ranked.length - RECAP_TOP),
    links,
    questions: questions.slice(-RECAP_TOP),
    pinned: pinned.slice(-3),
    reacted: reacted.slice(0, 3),
    mentions: mentions.slice(-RECAP_TOP),
    attachments,
    polls,
  };
}

export function recapLines(summary: RecapSummary): { label: string; value: string; group: string }[] {
  const lines: { label: string; value: string; group: string }[] = [];
  const people = summary.participants.map((person) => `${person.name} (${person.count})`).join(", ");
  lines.push({
    label: "Participants",
    value: people === "" ? "personne" : summary.others > 0 ? `${people} et ${summary.others} autre${summary.others > 1 ? "s" : ""}` : people,
    group: "Vue d'ensemble",
  });
  const extras: string[] = [];
  if (summary.attachments > 0) {
    extras.push(`${summary.attachments} pièce${summary.attachments > 1 ? "s" : ""} jointe${summary.attachments > 1 ? "s" : ""}`);
  }
  if (summary.polls > 0) {
    extras.push(`${summary.polls} sondage${summary.polls > 1 ? "s" : ""}`);
  }
  if (extras.length > 0) {
    lines.push({ label: "Partagé", value: extras.join(", "), group: "Vue d'ensemble" });
  }
  for (const mention of summary.mentions) {
    lines.push({ label: `Vous mentionne : ${mention.author}`, value: mention.excerpt, group: "Pour vous" });
  }
  for (const question of summary.questions) {
    lines.push({ label: `Question de ${question.author}`, value: question.excerpt, group: "Questions posées" });
  }
  for (const link of summary.links) {
    lines.push({ label: `${link.host} (${link.author})`, value: link.url, group: "Liens partagés" });
  }
  for (const quote of summary.pinned) {
    lines.push({ label: `Épinglé : ${quote.author}`, value: quote.excerpt, group: "Messages marquants" });
  }
  for (const quote of summary.reacted) {
    lines.push({ label: `${quote.reactions} réactions : ${quote.author}`, value: quote.excerpt, group: "Messages marquants" });
  }
  return lines;
}
