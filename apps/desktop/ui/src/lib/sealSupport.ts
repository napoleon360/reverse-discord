export const SEALED_CODECS = ["vp9", "h264", "vp8"] as const;

export function canSealMedia(): boolean {
  return (
    typeof RTCRtpScriptTransform === "function" &&
    typeof Worker === "function" &&
    typeof WebAssembly === "object" &&
    globalThis.crypto?.subtle !== undefined
  );
}
