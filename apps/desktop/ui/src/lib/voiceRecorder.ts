import { VOICE_NOTE_MAX_MS, WAVEFORM_BARS, downsample, encodeWaveform } from "./voiceNote";

const SAMPLE_MS = 50;
const RECORDER_TYPES: readonly string[] = [
  "audio/webm;codecs=opus",
  "audio/ogg;codecs=opus",
  "audio/webm",
];

export type RecordedNote = { blob: Blob; durationMs: number; waveform: string; type: string };

export type NoteRecorder = {
  readonly startedAt: number;
  levels: () => readonly number[];
  stop: () => Promise<RecordedNote>;
  cancel: () => void;
};

export function recorderType(): string | null {
  if (typeof MediaRecorder === "undefined") {
    return null;
  }
  return RECORDER_TYPES.find((type) => MediaRecorder.isTypeSupported(type)) ?? null;
}

export async function recordNote(stream: MediaStream): Promise<NoteRecorder> {
  const type = recorderType();
  if (type === null) {
    throw new Error("Enregistrement audio indisponible dans ce navigateur");
  }
  const recorder = new MediaRecorder(stream, { mimeType: type, audioBitsPerSecond: 48_000 });
  const context = new AudioContext();
  const source = context.createMediaStreamSource(stream);
  const analyser = context.createAnalyser();
  analyser.fftSize = 1024;
  source.connect(analyser);
  const samples = new Float32Array(analyser.fftSize);
  const levels: number[] = [];
  const chunks: Blob[] = [];
  const startedAt = performance.now();
  const sampler = setInterval(() => {
    analyser.getFloatTimeDomainData(samples);
    let peak = 0;
    for (const sample of samples) {
      peak = Math.max(peak, Math.abs(sample));
    }
    levels.push(Math.min(1, Math.sqrt(peak)));
  }, SAMPLE_MS);
  recorder.ondataavailable = (event: BlobEvent) => {
    if (event.data.size > 0) {
      chunks.push(event.data);
    }
  };
  const release = (): void => {
    clearInterval(sampler);
    source.disconnect();
    void context.close().catch(() => undefined);
    for (const track of stream.getTracks()) {
      track.stop();
    }
  };
  recorder.start(1_000);
  return {
    startedAt,
    levels: () => levels,
    stop: () =>
      new Promise<RecordedNote>((resolve, reject) => {
        recorder.onstop = () => {
          const durationMs = Math.min(performance.now() - startedAt, VOICE_NOTE_MAX_MS);
          release();
          const essence = type.split(";")[0];
          const blob = new Blob(chunks, { type: essence });
          if (blob.size === 0) {
            reject(new Error("Enregistrement vide"));
            return;
          }
          resolve({
            blob,
            durationMs,
            waveform: encodeWaveform(downsample(levels, WAVEFORM_BARS)),
            type: essence,
          });
        };
        recorder.onerror = () => {
          release();
          reject(new Error("Enregistrement interrompu"));
        };
        if (recorder.state === "inactive") {
          release();
          reject(new Error("Enregistrement déjà arrêté"));
        } else {
          recorder.stop();
        }
      }),
    cancel: () => {
      recorder.onstop = null;
      if (recorder.state !== "inactive") {
        recorder.stop();
      }
      release();
    },
  };
}
