import type { Id } from "../api";
import { decodeFrames, encodeAgain, encodeOpus } from "./codec";
import type { ClipDraft } from "./drafts";
import { GIF_FPS, GIF_MAX_MS, GIF_WIDTH, GifWriter } from "./gif";
import { mixTracks, samplesOf } from "./mix";
import type { Mixed, Pcm } from "./mix";
import type { VideoChunk } from "./ring";
import { nearestKey, planCut, thumbnailTimes } from "./timeline";
import type { Range } from "./timeline";
import { muxWebm } from "./webm";

export const SOUND_KEY = "sound";
export const WEBM_TYPE = "video/webm";
const THUMBNAIL_HEIGHT = 104;

export type Gains = Readonly<Record<string, number>>;

export type Permit = () => string | null;

export type AskedPermit = () => Promise<string | null>;

export type RenderedClip = { blob: Blob; durationMs: number; voices: Id[]; sound: boolean };

export class ClipRefused extends Error {
  constructor(message: string) {
    super(message);
    this.name = "ClipRefused";
  }
}

export function insist(permit: Permit): void {
  const refusal = permit();
  if (refusal !== null) {
    throw new ClipRefused(refusal);
  }
}

export async function insistAsked(ask: AskedPermit): Promise<void> {
  const refusal = await ask();
  if (refusal !== null) {
    throw new ClipRefused(refusal);
  }
}

export function usedVoices(draft: ClipDraft, gains: Gains): Id[] {
  return draft.voices.filter((voice) => (gains[voice.userId] ?? 1) > 0).map((voice) => voice.userId);
}

export function usesSound(draft: ClipDraft, gains: Gains): boolean {
  return draft.sound !== null && (gains[SOUND_KEY] ?? 1) > 0;
}

export function mixDraft(draft: ClipDraft, gains: Gains, range: Range): Mixed | null {
  const tracks: { pcm: Pcm; gain: number }[] = draft.voices
    .filter((voice) => (gains[voice.userId] ?? 1) > 0)
    .map((voice) => ({ pcm: { left: voice.pcm, right: voice.pcm }, gain: gains[voice.userId] ?? 1 }));
  if (draft.sound !== null && usesSound(draft, gains)) {
    tracks.push({ pcm: draft.sound, gain: gains[SOUND_KEY] ?? 1 });
  }
  return tracks.length === 0 ? null : mixTracks(tracks, samplesOf(range.start), samplesOf(range.end - range.start));
}

async function cutVideo(draft: ClipDraft, range: Range, precise: boolean, alive: () => boolean): Promise<{ origin: number; chunks: VideoChunk[] }> {
  const plan = planCut(draft.video, range, precise);
  if (plan === null) {
    throw new Error("Ce passage est trop court pour en faire un clip.");
  }
  if (plan.redo === null) {
    return { origin: plan.origin, chunks: plan.copy };
  }
  try {
    const { decode, from, to } = plan.redo;
    const remade = await encodeAgain(decode, from, to, draft, alive);
    return { origin: plan.origin, chunks: [...remade, ...plan.copy] };
  } catch (failure) {
    const safe = planCut(draft.video, range, false);
    if (safe === null) {
      throw failure;
    }
    return { origin: safe.origin, chunks: safe.copy };
  }
}

export async function renderClip(draft: ClipDraft, range: Range, gains: Gains, precise: boolean, permit: Permit): Promise<RenderedClip> {
  insist(permit);
  const alive = (): boolean => permit() === null;
  const voices = usedVoices(draft, gains);
  const sound = usesSound(draft, gains);
  const { origin, chunks } = await cutVideo(draft, range, precise, alive);
  insist(permit);
  const mixed = mixDraft(draft, gains, { start: origin, end: range.end });
  const audio = mixed === null ? null : await encodeOpus(mixed, alive);
  insist(permit);
  const durationMs = range.end - origin;
  const bytes = muxWebm({
    width: draft.width,
    height: draft.height,
    durationMs,
    video: chunks.map((chunk) => ({ ...chunk, at: chunk.at - origin })),
    audio,
  });
  return { blob: new Blob([bytes], { type: WEBM_TYPE }), durationMs, voices, sound };
}

function surfaceOf(draft: ClipDraft, width: number): { canvas: OffscreenCanvas; surface: OffscreenCanvasRenderingContext2D } {
  const wide = Math.min(width, draft.width);
  const canvas = new OffscreenCanvas(wide, Math.max(1, Math.round((draft.height * wide) / draft.width)));
  const surface = canvas.getContext("2d", { alpha: false, willReadFrequently: true });
  if (surface === null) {
    throw new Error("Cet appareil ne peut pas préparer les images du clip.");
  }
  return { canvas, surface };
}

export async function renderGif(draft: ClipDraft, range: Range, permit: Permit): Promise<RenderedClip> {
  insist(permit);
  const alive = (): boolean => permit() === null;
  const end = Math.min(range.end, range.start + GIF_MAX_MS);
  const { canvas, surface } = surfaceOf(draft, GIF_WIDTH);
  const writer = new GifWriter(canvas.width, canvas.height);
  const step = 1_000 / GIF_FPS;
  let due = range.start;
  let painted = false;
  const emit = (): void => {
    writer.add(surface.getImageData(0, 0, canvas.width, canvas.height).data, Math.min(step, end - due));
    due += step;
  };
  let before = 0;
  draft.video.forEach((chunk, index) => {
    if (chunk.key && chunk.at <= range.start) {
      before = index;
    }
  });
  await decodeFrames(
    draft.video.slice(before).filter((chunk) => chunk.at < end),
    (frame, at) => {
      while (painted && at > due && due < end) {
        emit();
      }
      surface.drawImage(frame, 0, 0, canvas.width, canvas.height);
      painted = true;
    },
    alive,
  );
  while (painted && due < end - 1) {
    emit();
  }
  insist(permit);
  return { blob: writer.finish(), durationMs: end - range.start, voices: [], sound: false };
}

export async function drawThumbnails(draft: ClipDraft, canvases: readonly HTMLCanvasElement[], permit: Permit): Promise<void> {
  const wanted = thumbnailTimes(draft.duration, canvases.length).map((time) => nearestKey(draft.video, time));
  const keys = draft.video.filter((chunk) => chunk.key && wanted.includes(chunk.at));
  await decodeFrames(
    keys,
    (frame, at) => {
      canvases.forEach((canvas, index) => {
        if (wanted[index] === null || Math.abs((wanted[index] ?? 0) - at) > 1) {
          return;
        }
        canvas.width = Math.round((THUMBNAIL_HEIGHT * frame.displayWidth) / frame.displayHeight);
        canvas.height = THUMBNAIL_HEIGHT;
        canvas.getContext("2d")?.drawImage(frame, 0, 0, canvas.width, canvas.height);
      });
    },
    () => permit() === null,
  );
}
