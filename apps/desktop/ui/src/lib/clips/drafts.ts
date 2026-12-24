import type { Id } from "../api";
import { mixedStanding, pictureStanding, voiceStanding } from "./consent";
import type { ClipView, Standing } from "./consent";
import type { Pcm } from "./mix";
import type { MomentKind } from "./moments";
import type { VideoChunk } from "./ring";

export type ClipVoice = { userId: Id; pcm: Int16Array };

export type ClipSound = { pcm: Pcm; witnesses: Id[] };

export type ClipDraft = {
  id: number;
  takenAt: number;
  channelId: Id | null;
  owner: Id;
  own: boolean;
  width: number;
  height: number;
  fps: number;
  bitrate: number;
  duration: number;
  video: VideoChunk[];
  voices: ClipVoice[];
  sound: ClipSound | null;
  moment: MomentKind | null;
};

export type DraftReview = { picture: Standing; voices: Map<Id, Standing>; sound: Standing | null };

export const DRAFTS_MAX = 6;
export const DRAFTS_BYTES_MAX = 220 * 1024 * 1024;

export function draftBytes(draft: ClipDraft): number {
  const video = draft.video.reduce((sum, chunk) => sum + chunk.data.byteLength, 0);
  const voices = draft.voices.reduce((sum, voice) => sum + voice.pcm.byteLength, 0);
  const sound = draft.sound === null ? 0 : draft.sound.pcm.left.byteLength + draft.sound.pcm.right.byteLength;
  return video + voices + sound;
}

export function reviewDraft(draft: ClipDraft, view: ClipView): DraftReview {
  return {
    picture: pictureStanding(view, draft.owner, draft.channelId),
    voices: new Map(draft.voices.map((voice) => [voice.userId, voiceStanding(view, voice.userId, draft.channelId)])),
    sound: draft.sound === null ? null : mixedStanding(view, draft.sound.witnesses, draft.channelId),
  };
}

export function exportable(review: DraftReview): boolean {
  return review.picture === "allowed" && review.sound !== "waiting" && ![...review.voices.values()].includes("waiting");
}

function wipeVoice(voice: ClipVoice): void {
  voice.pcm.fill(0);
}

function wipeSound(sound: ClipSound): void {
  sound.pcm.left.fill(0);
  sound.pcm.right.fill(0);
}

export function wipeDraft(draft: ClipDraft): void {
  for (const chunk of draft.video) {
    chunk.data.fill(0);
  }
  draft.voices.forEach(wipeVoice);
  if (draft.sound !== null) {
    wipeSound(draft.sound);
  }
  draft.video = [];
  draft.voices = [];
  draft.sound = null;
}

export class DraftShelf {
  private drafts: ClipDraft[] = [];
  private seed = 0;
  private readonly changed: (drafts: readonly ClipDraft[]) => void;
  private readonly maxBytes: number;

  constructor(changed: (drafts: readonly ClipDraft[]) => void, maxBytes: number = DRAFTS_BYTES_MAX) {
    this.changed = changed;
    this.maxBytes = maxBytes;
  }

  get list(): readonly ClipDraft[] {
    return this.drafts;
  }

  get bytes(): number {
    return this.drafts.reduce((sum, draft) => sum + draftBytes(draft), 0);
  }

  find(id: number): ClipDraft | null {
    return this.drafts.find((draft) => draft.id === id) ?? null;
  }

  add(draft: Omit<ClipDraft, "id">): ClipDraft {
    this.seed += 1;
    const kept: ClipDraft = { ...draft, id: this.seed };
    this.drafts = [kept, ...this.drafts];
    while (this.drafts.length > 1 && (this.drafts.length > DRAFTS_MAX || this.bytes > this.maxBytes)) {
      const oldest = this.drafts.pop();
      if (oldest !== undefined) {
        wipeDraft(oldest);
      }
    }
    this.changed(this.drafts);
    return kept;
  }

  remove(id: number): void {
    const found = this.find(id);
    if (found !== null) {
      this.drafts = this.drafts.filter((draft) => draft !== found);
      wipeDraft(found);
      this.changed(this.drafts);
    }
  }

  clear(): void {
    if (this.drafts.length === 0) {
      return;
    }
    this.drafts.forEach(wipeDraft);
    this.drafts = [];
    this.changed(this.drafts);
  }

  review(view: ClipView): void {
    let touched = false;
    const kept: ClipDraft[] = [];
    for (const draft of this.drafts) {
      const review = reviewDraft(draft, view);
      if (review.picture === "refused") {
        wipeDraft(draft);
        touched = true;
        continue;
      }
      const refused = draft.voices.filter((voice) => review.voices.get(voice.userId) === "refused");
      if (refused.length > 0) {
        refused.forEach(wipeVoice);
        draft.voices = draft.voices.filter((voice) => !refused.includes(voice));
        touched = true;
      }
      if (review.sound === "refused" && draft.sound !== null) {
        wipeSound(draft.sound);
        draft.sound = null;
        touched = true;
      }
      kept.push(draft);
    }
    if (touched) {
      this.drafts = kept;
      this.changed(this.drafts);
    }
  }
}
