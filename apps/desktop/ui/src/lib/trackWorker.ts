type Generator = { track: MediaStreamTrack; writable: WritableStream<VideoFrame> };
type Place = {
  VideoTrackGenerator?: new () => Generator;
  postMessage: (message: unknown, transfer?: Transferable[]) => void;
  onmessage: ((event: MessageEvent<VideoFrame>) => void) | null;
};

export function serve(place: Place): void {
  const Made = place.VideoTrackGenerator;
  let writer: WritableStreamDefaultWriter<VideoFrame> | null = null;
  place.onmessage = ({ data }) => {
    if (writer === null) {
      data.close();
      return;
    }
    writer.write(data).then(
      () => place.postMessage({ settled: true }),
      () => {
        data.close();
        place.postMessage({ settled: false });
      },
    );
  };
  if (typeof Made !== "function") {
    place.postMessage({ ready: false });
    return;
  }
  const generator = new Made();
  writer = generator.writable.getWriter();
  place.postMessage({ ready: true, track: generator.track }, [generator.track as unknown as Transferable]);
}

if (typeof document === "undefined" && "importScripts" in globalThis) {
  serve(globalThis as unknown as Place);
}
