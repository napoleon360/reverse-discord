export type VideoSink = {
  track: MediaStreamTrack;
  ready: () => boolean;
  push: (frame: VideoFrame, settled: () => void) => void;
  close: () => void;
};

export const WRITE_BACKLOG = 2;
export const WORKER_ANSWER_MS = 1500;
type Told = { ready?: boolean; track?: MediaStreamTrack; settled?: boolean };

export function openTrackWorker(): Worker {
  return new Worker(new URL("./trackWorker.ts", import.meta.url), { type: "module" });
}

export function workerSink(open: () => Worker = openTrackWorker): Promise<VideoSink | null> {
  return new Promise((resolve) => {
    let worker: Worker;
    try {
      worker = open();
    } catch {
      resolve(null);
      return;
    }
    const waiting: (() => void)[] = [];
    const give = (sink: VideoSink | null): void => {
      clearTimeout(timer);
      if (sink === null) {
        worker.terminate();
      }
      resolve(sink);
    };
    const timer = setTimeout(() => give(null), WORKER_ANSWER_MS);
    worker.onerror = () => {
      waiting.splice(0).forEach((settled) => settled());
      give(null);
    };
    worker.onmessage = ({ data }: MessageEvent<Told>) => {
      if (data.settled !== undefined) {
        waiting.shift()?.();
        return;
      }
      const track = data.track;
      if (data.ready !== true || track === undefined) {
        give(null);
        return;
      }
      give({
        track,
        ready: () => waiting.length < WRITE_BACKLOG,
        push: (frame, settled) => {
          waiting.push(settled);
          worker.postMessage(frame, [frame]);
        },
        close: () => {
          track.stop();
          worker.terminate();
        },
      });
    };
  });
}

export async function workerMakesTracks(open?: () => Worker): Promise<boolean> {
  const sink = await workerSink(open);
  sink?.close();
  return sink !== null;
}
