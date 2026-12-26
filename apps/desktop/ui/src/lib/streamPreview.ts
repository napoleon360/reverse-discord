import type { Id } from "./api";
import { getBaseUrl, getToken, idSegment } from "./api";
import {
  firstPreviewDelay,
  PREVIEW_PERIOD_MS,
  PREVIEW_QUALITIES,
  PREVIEW_TYPES,
  previewBox,
  previewFits,
} from "./voicePro";

export type LoadedPreview = { url: string; capturedAt: number | null };

let lastUploadAt: number | null = null;

function headers(extra: Record<string, string> = {}): Record<string, string> {
  const token = getToken();
  return token === null ? extra : { ...extra, authorization: `Bearer ${token}` };
}

function encode(canvas: HTMLCanvasElement, type: string, quality: number): Promise<Blob | null> {
  return new Promise((resolve) => canvas.toBlob((blob) => resolve(blob), type, quality));
}

export async function snapshot(video: HTMLVideoElement): Promise<Blob | null> {
  if (video.readyState < 2 || video.videoWidth === 0) {
    return null;
  }
  const box = previewBox(video.videoWidth, video.videoHeight);
  const canvas = document.createElement("canvas");
  canvas.width = box.width;
  canvas.height = box.height;
  const drawn = canvas.getContext("2d");
  if (drawn === null) {
    return null;
  }
  drawn.drawImage(video, 0, 0, box.width, box.height);
  for (const type of PREVIEW_TYPES) {
    for (const quality of PREVIEW_QUALITIES) {
      const blob = await encode(canvas, type, quality);
      if (blob !== null && blob.type === type && previewFits(blob.size)) {
        return blob;
      }
    }
  }
  return null;
}

async function upload(blob: Blob): Promise<number> {
  try {
    const response = await fetch(`${getBaseUrl()}/api/v1/voice/stream-preview`, {
      method: "POST",
      headers: headers({ "content-type": blob.type }),
      body: blob,
    });
    return response.status;
  } catch {
    return 0;
  }
}

function refused(status: number): boolean {
  return status === 400 || status === 403 || status === 404;
}

export function startPreviewPublisher(stream: MediaStream, allowed: () => boolean): () => void {
  const video = document.createElement("video");
  video.muted = true;
  video.playsInline = true;
  video.srcObject = stream;
  void video.play().catch(() => undefined);
  let stopped = false;
  let timer: ReturnType<typeof setTimeout> | null = null;
  const stop = (): void => {
    stopped = true;
    if (timer !== null) {
      clearTimeout(timer);
    }
    video.pause();
    video.srcObject = null;
  };
  const tick = async (): Promise<void> => {
    if (stopped) {
      return;
    }
    if (stream.getVideoTracks()[0]?.readyState !== "live") {
      stop();
      return;
    }
    const blob = allowed() ? await snapshot(video).catch(() => null) : null;
    const status = blob !== null && !stopped && allowed() ? await upload(blob) : 0;
    if (status === 200) {
      lastUploadAt = Date.now();
    }
    if (refused(status)) {
      stop();
      return;
    }
    if (!stopped) {
      timer = setTimeout(() => void tick(), PREVIEW_PERIOD_MS);
    }
  };
  timer = setTimeout(() => void tick(), firstPreviewDelay(lastUploadAt, Date.now()));
  return stop;
}

export async function loadStreamPreview(channelId: Id, userId: Id): Promise<LoadedPreview | null> {
  try {
    const response = await fetch(
      `${getBaseUrl()}/api/v1/channels/${idSegment(channelId)}/stream-previews/${idSegment(userId)}`,
      { headers: headers(), cache: "no-store" },
    );
    if (!response.ok) {
      return null;
    }
    const stamp = Number(response.headers.get("x-rcord-captured-at"));
    const blob = await response.blob();
    return { url: URL.createObjectURL(blob), capturedAt: Number.isFinite(stamp) && stamp > 0 ? stamp : null };
  } catch {
    return null;
  }
}
