import type { DmChannel, Id, InviteInfo, Relationship, User } from "./api";

export type InviteSettings = { ttlSecs: number; maxUses: number };

export type InviteChoice = { value: number; label: string };

export type InviteTarget = {
  key: string;
  dmId: Id | null;
  userId: Id | null;
  title: string;
  subtitle: string;
  avatarUrl: string | null;
  group: boolean;
};

export const NO_LIMIT = 0;

export const EXPIRY_CHOICES: readonly InviteChoice[] = [
  { value: 1800, label: "30 minutes" },
  { value: 3600, label: "1 heure" },
  { value: 21_600, label: "6 heures" },
  { value: 43_200, label: "12 heures" },
  { value: 86_400, label: "1 jour" },
  { value: 604_800, label: "7 jours" },
  { value: NO_LIMIT, label: "Jamais" },
];

export const USE_CHOICES: readonly InviteChoice[] = [
  { value: NO_LIMIT, label: "Illimité" },
  { value: 1, label: "1 utilisation" },
  { value: 5, label: "5 utilisations" },
  { value: 10, label: "10 utilisations" },
  { value: 25, label: "25 utilisations" },
  { value: 50, label: "50 utilisations" },
  { value: 100, label: "100 utilisations" },
];

export const DEFAULT_INVITE: InviteSettings = { ttlSecs: 604_800, maxUses: NO_LIMIT };

const DIACRITICS = /[̀-ͯ]/g;

export function counted(count: number, singular: string): string {
  return `${count} ${singular}${count > 1 ? "s" : ""}`;
}

export function inviteNotice(settings: InviteSettings): string {
  const expiry = EXPIRY_CHOICES.find((choice) => choice.value === settings.ttlSecs);
  const lifetime =
    settings.ttlSecs === NO_LIMIT || expiry === undefined
      ? "Votre lien d'invitation n'expire jamais"
      : `Votre lien d'invitation expire dans ${expiry.label}`;
  return settings.maxUses === NO_LIMIT
    ? `${lifetime}.`
    : `${lifetime}, ou après ${counted(settings.maxUses, "utilisation")}.`;
}

export function reusableInvite(
  listed: readonly InviteInfo[],
  inviterId: Id,
  settings: InviteSettings,
  nowSecs: number,
): InviteInfo | null {
  const found = listed.find((invite) => {
    if (invite.inviter_id !== inviterId || (invite.max_uses ?? NO_LIMIT) !== settings.maxUses) {
      return false;
    }
    if (settings.maxUses !== NO_LIMIT && invite.uses > 0) {
      return false;
    }
    if (invite.expires_at === null) {
      return settings.ttlSecs === NO_LIMIT;
    }
    return (
      settings.ttlSecs !== NO_LIMIT &&
      invite.expires_at - invite.created_at === settings.ttlSecs &&
      invite.expires_at - nowSecs >= settings.ttlSecs / 2
    );
  });
  return found ?? null;
}

function shownName(user: User): string {
  return user.display_name ?? user.username;
}

export function inviteTargets(
  dms: readonly DmChannel[],
  relationships: readonly Relationship[],
  selfId: Id | null,
  memberIds: ReadonlySet<Id>,
): InviteTarget[] {
  const blocked = new Set(
    relationships.filter((entry) => entry.kind === "blocked").map((entry) => entry.user.id),
  );
  const targets: InviteTarget[] = [];
  const listed = new Set<string>();
  const add = (target: InviteTarget): void => {
    if (!listed.has(target.key)) {
      listed.add(target.key);
      targets.push(target);
    }
  };
  for (const channel of dms) {
    if (channel.is_encrypted === true) {
      continue;
    }
    const others = channel.recipients.filter((user) => user.id !== selfId);
    if (channel.is_group) {
      add({
        key: `dm:${channel.id}`,
        dmId: channel.id,
        userId: null,
        title: channel.name ?? others.map(shownName).join(", "),
        subtitle: `Groupe · ${counted(channel.recipients.length, "membre")}`,
        avatarUrl: null,
        group: true,
      });
      continue;
    }
    const other = others[0];
    if (other === undefined || blocked.has(other.id) || memberIds.has(other.id)) {
      continue;
    }
    add({
      key: `user:${other.id}`,
      dmId: channel.id,
      userId: other.id,
      title: shownName(other),
      subtitle: `@${other.username}`,
      avatarUrl: other.avatar_url,
      group: false,
    });
  }
  for (const relation of relationships) {
    if (relation.kind !== "friend" || memberIds.has(relation.user.id)) {
      continue;
    }
    add({
      key: `user:${relation.user.id}`,
      dmId: null,
      userId: relation.user.id,
      title: shownName(relation.user),
      subtitle: `@${relation.user.username}`,
      avatarUrl: relation.user.avatar_url,
      group: false,
    });
  }
  return targets;
}

function folded(text: string): string {
  return text.normalize("NFD").replace(DIACRITICS, "").toLowerCase().trim();
}

export function filterTargets(targets: readonly InviteTarget[], query: string): InviteTarget[] {
  const words = folded(query).split(/\s+/).filter((word) => word !== "");
  if (words.length === 0) {
    return [...targets];
  }
  return targets.filter((target) => {
    const haystack = folded(`${target.title} ${target.subtitle}`);
    return words.every((word) => haystack.includes(word));
  });
}
