type HandlePage = {
  setCaptureHandleConfig?: (config: { handle: string; exposeOrigin: boolean; permittedOrigins: string[] }) => void;
};

type HandleTrack = { getCaptureHandle?: () => object | null };

let marked = false;

export function markOwnTab(devices: object | undefined, origin: string): void {
  const page = devices as HandlePage | undefined;
  if (marked || typeof page?.setCaptureHandleConfig !== "function") {
    return;
  }
  try {
    page.setCaptureHandleConfig({ handle: "rcord", exposeOrigin: false, permittedOrigins: [origin] });
    marked = true;
  } catch {
    marked = false;
  }
}

export function anotherSite(track: object): boolean {
  const { getCaptureHandle } = track as HandleTrack;
  return marked && typeof getCaptureHandle === "function" && getCaptureHandle.call(track) === null;
}
