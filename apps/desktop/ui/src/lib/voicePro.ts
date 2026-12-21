export type PreviewBox = { width: number; height: number };

export type VoiceInvite = {
  id: string;
  fromId: string;
  fromName: string;
  avatarUrl: string | null;
  guildId: string;
  guildName: string;
  channelId: string;
  channelName: string;
  expiresAt: number;
};

export const PREVIEW_MAX_BYTES = 25 * 1024;
export const PREVIEW_PERIOD_MS = 15_000;
export const PREVIEW_FIRST_DELAY_MS = 2_500;
export const PREVIEW_SPACING_MS = 10_000;
export const PREVIEW_MAX_WIDTH = 320;
export const PREVIEW_MAX_HEIGHT = 180;

export function firstPreviewDelay(lastUploadAt: number | null, now: number): number {
  if (lastUploadAt === null) {
    return PREVIEW_FIRST_DELAY_MS;
  }
  return Math.max(PREVIEW_FIRST_DELAY_MS, lastUploadAt + PREVIEW_SPACING_MS - now);
}
export const PREVIEW_QUALITIES: readonly number[] = [0.7, 0.55, 0.4, 0.28];
export const PREVIEW_TYPES: readonly string[] = ["image/webp", "image/jpeg"];
export const INVITES_SHOWN_MAX = 3;

export function previewBox(width: number, height: number): PreviewBox {
  if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) {
    return { width: PREVIEW_MAX_WIDTH, height: PREVIEW_MAX_HEIGHT };
  }
  const scale = Math.min(1, PREVIEW_MAX_WIDTH / width, PREVIEW_MAX_HEIGHT / height);
  return { width: Math.max(1, Math.round(width * scale)), height: Math.max(1, Math.round(height * scale)) };
}

export function previewFits(size: number): boolean {
  return Number.isFinite(size) && size > 0 && size <= PREVIEW_MAX_BYTES;
}

export function previewAge(capturedAt: number | null, now: number): string {
  if (capturedAt === null || !Number.isFinite(capturedAt)) {
    return "Aperçu du direct";
  }
  const seconds = Math.max(0, Math.round(now - capturedAt));
  return seconds < 5 ? "Aperçu à l'instant" : `Aperçu d'il y a ${seconds} s`;
}

function text(value: unknown): string | null {
  return typeof value === "string" && value !== "" ? value : null;
}

export function readVoiceInvite(payload: Record<string, unknown>): VoiceInvite | null {
  const from = typeof payload.from === "object" && payload.from !== null ? (payload.from as Record<string, unknown>) : {};
  const id = text(payload.id);
  const fromId = text(from.id);
  const guildId = text(payload.guild_id);
  const channelId = text(payload.channel_id);
  const expiresAt = typeof payload.expires_at === "number" ? payload.expires_at : null;
  if (id === null || fromId === null || guildId === null || channelId === null || expiresAt === null) {
    return null;
  }
  return {
    id,
    fromId,
    fromName: text(from.display_name) ?? text(from.username) ?? "Quelqu'un",
    avatarUrl: text(from.avatar_url),
    guildId,
    guildName: text(payload.guild_name) ?? "un serveur",
    channelId,
    channelName: text(payload.channel_name) ?? "un salon vocal",
    expiresAt,
  };
}

export function liveInvites(invites: readonly VoiceInvite[], now: number): VoiceInvite[] {
  const seen = new Set<string>();
  const kept: VoiceInvite[] = [];
  for (const invite of [...invites].reverse()) {
    const key = `${invite.fromId}:${invite.channelId}`;
    if (invite.expiresAt > now && !seen.has(key)) {
      seen.add(key);
      kept.unshift(invite);
    }
  }
  return kept.slice(-INVITES_SHOWN_MAX);
}

export function inviteLine(invite: VoiceInvite): string {
  return `${invite.fromName} vous invite dans ${invite.channelName} (${invite.guildName})`;
}

export function inviteRefusal(code: number | null, status: number, message = ""): string {
  if (code === 40084) {
    return "Ce membre ne peut pas rejoindre votre salon vocal (bloqué, hors du serveur ou sans accès).";
  }
  if (status === 429) {
    return "Vous venez déjà de l'inviter : patientez un peu avant de sonner à nouveau.";
  }
  if (status === 400 && message.includes("already")) {
    return "Ce membre est déjà dans votre salon vocal.";
  }
  if (status === 400) {
    return "Rejoignez un salon vocal de serveur pour inviter quelqu'un.";
  }
  return "L'invitation n'a pas pu être envoyée.";
}
