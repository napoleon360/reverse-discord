type Scope = Record<string, unknown>;

export const ENGINE_CAPS = [
  "peerConnection",
  "userMedia",
  "displayMedia",
  "trackGenerator",
  "trackWorker",
  "trackProcessor",
  "videoFrame",
  "videoEncoder",
  "audioEncoder",
  "audioWorklet",
  "scriptTransform",
  "encodedStreams",
  "offscreenCanvas",
  "canvasCapture",
  "webAssembly",
  "webAuthn",
  "sharedMemory",
] as const;

export type EngineCap = (typeof ENGINE_CAPS)[number];
export type EngineCaps = Readonly<Record<EngineCap, boolean>>;
export type SinkRoute = "generator" | "worker" | "canvas";
export type EffectRoute = "insertable" | "canvas";

export const CAP_LABELS: Readonly<Record<EngineCap, { api: string; use: string }>> = {
  peerConnection: { api: "RTCPeerConnection", use: "Appels vocaux et vidéo" },
  userMedia: { api: "getUserMedia", use: "Micro et caméra" },
  displayMedia: { api: "getDisplayMedia", use: "Partage d'écran par le moteur web" },
  trackGenerator: { api: "MediaStreamTrackGenerator", use: "Partage natif et arrière-plan, voie rapide" },
  trackWorker: { api: "VideoTrackGenerator", use: "Partage natif, première voie de repli" },
  trackProcessor: { api: "MediaStreamTrackProcessor", use: "Arrière-plan de la caméra, voie rapide" },
  videoFrame: { api: "VideoFrame", use: "Images du partage natif" },
  videoEncoder: { api: "VideoEncoder", use: "Clips et relais vidéo" },
  audioEncoder: { api: "AudioEncoder", use: "Clips et relais vocal" },
  audioWorklet: { api: "AudioWorklet", use: "Réduction du bruit et son du partage natif" },
  scriptTransform: { api: "RTCRtpScriptTransform", use: "Chiffrement de bout en bout du vocal" },
  encodedStreams: { api: "createEncodedStreams", use: "Ancienne voie de chiffrement, non utilisée" },
  offscreenCanvas: { api: "OffscreenCanvas", use: "Arrière-plan de la caméra, voie rapide" },
  canvasCapture: { api: "canvas.captureStream", use: "Voie de repli du partage et de l'arrière-plan" },
  webAssembly: { api: "WebAssembly", use: "IA locale contre le bruit et chiffrement" },
  webAuthn: { api: "WebAuthn", use: "Passkeys" },
  sharedMemory: { api: "Mémoire partagée WebView2", use: "Partage natif sans copie" },
};

function record(value: unknown): Scope | null {
  return (typeof value === "object" || typeof value === "function") && value !== null ? (value as Scope) : null;
}

function made(scope: Scope, name: string): boolean {
  return typeof scope[name] === "function";
}

function proto(scope: Scope, name: string, method: string): boolean {
  return typeof record(record(scope[name])?.prototype)?.[method] === "function";
}

export function detectCaps(scope: Scope = globalThis as unknown as Scope): EngineCaps {
  const media = record(record(scope.navigator)?.mediaDevices);
  const bridge = record(record(scope.chrome)?.webview);
  return {
    peerConnection: made(scope, "RTCPeerConnection"),
    userMedia: typeof media?.getUserMedia === "function",
    displayMedia: typeof media?.getDisplayMedia === "function",
    trackGenerator: made(scope, "MediaStreamTrackGenerator"),
    trackWorker: made(scope, "VideoTrackGenerator"),
    trackProcessor: made(scope, "MediaStreamTrackProcessor"),
    videoFrame: made(scope, "VideoFrame"),
    videoEncoder: made(scope, "VideoEncoder"),
    audioEncoder: made(scope, "AudioEncoder"),
    audioWorklet: made(scope, "AudioWorkletNode") && made(scope, "AudioContext"),
    scriptTransform: made(scope, "RTCRtpScriptTransform"),
    encodedStreams: proto(scope, "RTCRtpSender", "createEncodedStreams"),
    offscreenCanvas: made(scope, "OffscreenCanvas"),
    canvasCapture: proto(scope, "HTMLCanvasElement", "captureStream"),
    webAssembly: typeof record(scope.WebAssembly)?.compile === "function",
    webAuthn: made(scope, "PublicKeyCredential"),
    sharedMemory: typeof bridge?.addEventListener === "function",
  };
}

const ENGINES: readonly (readonly [string, string])[] = [
  ["Firefox", "Firefox"],
  ["Chrome", "Chromium"],
  ["AppleWebKit", "WebKit"],
];

let known: EngineCaps | null = null;

export function engineCaps(): EngineCaps {
  known ??= detectCaps();
  return known;
}

export function forgetCaps(): void {
  known = null;
}

export async function trackWorkerCaps(probe: () => Promise<boolean>): Promise<EngineCaps> {
  const caps = engineCaps();
  if (!caps.trackWorker && (await probe().catch(() => false))) {
    known = { ...caps, trackWorker: true };
  }
  return engineCaps();
}

export function sinkRoutes(caps: EngineCaps): SinkRoute[] {
  if (!caps.videoFrame) {
    return [];
  }
  if (caps.trackGenerator) {
    return ["generator"];
  }
  return caps.canvasCapture ? ["worker", "canvas"] : ["worker"];
}

export function shareRoute(wanted: "native" | "web", caps: EngineCaps, windows: boolean): "native" | "web" | null {
  if (wanted === "web") {
    return "web";
  }
  if (windows && caps.videoFrame && (caps.trackGenerator || caps.trackWorker || caps.canvasCapture)) {
    return "native";
  }
  return caps.displayMedia ? "web" : null;
}

export function effectRoute(caps: EngineCaps): EffectRoute | null {
  if (caps.trackGenerator && caps.trackProcessor && caps.videoFrame && caps.offscreenCanvas) {
    return "insertable";
  }
  return caps.canvasCapture ? "canvas" : null;
}

export function engineName(userAgent: string): string {
  for (const [mark, name] of ENGINES) {
    const version = userAgent.split(`${mark}/`)[1]?.match(/^\d+(?:\.\d+){0,3}/)?.[0];
    if (version !== undefined) {
      return `${name} ${version}`;
    }
  }
  return "Moteur inconnu";
}

export function capsText(caps: EngineCaps, engine: string): string {
  return [`Moteur : ${engine}`, ...ENGINE_CAPS.map((cap) => `${CAP_LABELS[cap].api} : ${caps[cap] ? "oui" : "non"}`)].join("\n");
}
