import { IDLE_SEAL, MediaCipher } from "./mediaCipher";
import type { CipherNews, CipherOrder } from "./voiceCryptoWorker";
import { canSealMedia } from "./sealSupport";
import { sealState } from "./sealView";

export const SEAL_START_MS = 10_000;
export const PULSE_MS = 5_000;
export const PULSE_MISSES = 3;

let current: MediaCipher | null = null;
let opened = 0;

export function openCipher(selfId: string, onBroken: (failure: Error) => void): Promise<MediaCipher> {
  current?.close();
  if (!canSealMedia()) {
    return Promise.reject(new Error("Cet appareil ne sait pas chiffrer le son et l'image d'un appel"));
  }
  opened += 1;
  const turn = opened;
  const worker = new Worker(new URL("./voiceCryptoWorker.ts", import.meta.url), {
    type: "module",
    name: "rcord-appel-chiffre",
  });
  return new Promise((resolve, reject) => {
    let cipher: MediaCipher | null = null;
    let pulse: ReturnType<typeof setInterval> | undefined;
    let asked = false;
    let missed = 0;
    const stop = (failure: Error): void => {
      clearTimeout(timer);
      clearInterval(pulse);
      worker.terminate();
      if (cipher === null) {
        reject(failure);
      } else if (cipher === current) {
        cipher.lost();
        onBroken(failure);
      }
    };
    const feel = (): void => {
      missed = asked ? missed + 1 : 0;
      if (missed >= PULSE_MISSES) {
        stop(new Error("Le chiffrement de l'appel ne répond plus"));
        return;
      }
      asked = true;
      worker.postMessage({ type: "ping" } satisfies CipherOrder);
    };
    const timer = setTimeout(() => stop(new Error("Le chiffrement de l'appel n'a pas démarré")), SEAL_START_MS);
    worker.onerror = () => stop(new Error("Le chiffrement de l'appel s'est arrêté"));
    worker.onmessage = ({ data }: MessageEvent<CipherNews>) => {
      asked = false;
      if (data.type === "exhausted") {
        stop(new Error("Les clés de l'appel doivent être renouvelées"));
        return;
      }
      if (data.type !== "ready") {
        cipher?.heard(data);
        return;
      }
      clearTimeout(timer);
      cipher = new MediaCipher(
        {
          post: (order, transfer) => worker.postMessage(order, transfer ?? []),
          attach: (target, line) => {
            target.transform = new RTCRtpScriptTransform(worker, line);
          },
          close: () => {
            clearInterval(pulse);
            worker.terminate();
            if (cipher === current) {
              current = null;
              sealState.set(null);
            }
          },
          now: () => performance.now(),
          later: (run, ms) => setTimeout(run, ms),
          cancel: (handle) => clearTimeout(handle),
        },
        selfId,
        (state) => {
          if (cipher === current) {
            sealState.set(state);
          }
        },
      );
      pulse = setInterval(feel, PULSE_MS);
      if (turn === opened) {
        current = cipher;
        sealState.set(IDLE_SEAL);
      }
      resolve(cipher);
    };
  });
}
