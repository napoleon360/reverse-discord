export type CaptureSlot = {
  open: (start: () => Promise<MediaStream | null>) => Promise<MediaStream | null>;
  close: () => void;
};

export function captureSlot(stop: (stream: MediaStream) => void): CaptureSlot {
  let turn = 0;
  let held: MediaStream | null = null;

  function close(): void {
    turn += 1;
    const former = held;
    held = null;
    if (former !== null) {
      stop(former);
    }
  }

  async function open(start: () => Promise<MediaStream | null>): Promise<MediaStream | null> {
    close();
    const mine = turn;
    const stream = await start();
    if (stream === null) {
      return null;
    }
    if (mine !== turn) {
      stop(stream);
      return null;
    }
    held = stream;
    return stream;
  }

  return { open, close };
}
