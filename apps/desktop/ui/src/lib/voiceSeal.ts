import { IDLE_SEAL, MediaCipher } from "./mediaCipher";
import type { CipherNews } from "./voiceCryptoWorker";
import { canSealMedia } from "./sealSupport";
import { sealState } from "./sealView";

export const SEAL_START_MS = 10_000;

let current: MediaCipher | null = null;

export function openCipher(selfId: string, onBroken: (failure: Error) => void): Promise<MediaCipher> {
  current?.close();
  if (!canSealMedia()) {
    return Promise.reject(new Error("Cet appareil ne sait pas chiffrer le son et l'image d'un appel"));
  }
  const worker = new Worker(new URL("./voiceCryptoWorker.ts", import.meta.url), {
    type: "module",
    name: "rcord-appel-chiffre",
  });
  return new Promise((resolve, reject) => {
    let cipher: MediaCipher | null = null;
    const stop = (failure: Error): void => {
      clearTimeout(timer);
      worker.terminate();
      if (cipher === null) {
        reject(failure);
      } else if (cipher === current) {
        onBroken(failure);
      }
    };
    const timer = setTimeout(() => stop(new Error("Le chiffrement de l'appel n'a pas démarré")), SEAL_START_MS);
    worker.onerror = () => stop(new Error("Le chiffrement de l'appel s'est arrêté"));
    worker.onmessage = ({ data }: MessageEvent<CipherNews>) => {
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
        (state) => sealState.set(state),
      );
      current = cipher;
      sealState.set(IDLE_SEAL);
      resolve(cipher);
    };
  });
}
