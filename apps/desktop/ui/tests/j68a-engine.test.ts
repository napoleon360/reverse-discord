import assert from "node:assert/strict";
import { afterEach, test } from "node:test";
import { get } from "svelte/store";
import { hookModules } from "./support/modules.ts";

hookModules();

const caps = await import("../src/lib/engineCaps.ts");
const { WORKER_ANSWER_MS, workerMakesTracks, workerSink } = await import("../src/lib/trackSink.ts");
const { serve } = await import("../src/lib/trackWorker.ts");
const { applyCameraEffect } = await import("../src/lib/cameraEffects.ts");
const { canSealMedia } = await import("../src/lib/sealSupport.ts");
const noise = await import("../src/lib/noiseSuppression.ts");
const { noiseTracker, noiseStatus } = await import("../src/lib/noiseStatus.ts");
const { openVideoSink } = await import("../src/lib/desktopCapture.ts");

type Scope = Record<string, unknown>;
type Cap = (typeof caps.ENGINE_CAPS)[number];

function webview2(): Scope {
  const media = { getUserMedia: () => undefined, getDisplayMedia: () => undefined };
  return {
    RTCPeerConnection: class {},
    RTCRtpSender: class {
      createEncodedStreams(): void {}
    },
    RTCRtpScriptTransform: class {},
    MediaStreamTrackGenerator: class {},
    VideoTrackGenerator: class {},
    MediaStreamTrackProcessor: class {},
    VideoFrame: class {},
    VideoEncoder: class {},
    AudioEncoder: class {},
    AudioContext: class {},
    AudioWorkletNode: class {},
    OffscreenCanvas: class {},
    HTMLCanvasElement: class {
      captureStream(): void {}
    },
    PublicKeyCredential: class {},
    WebAssembly: { compile: () => undefined },
    navigator: { mediaDevices: media },
    chrome: { webview: { addEventListener: () => undefined } },
  };
}

const REMOVALS: Readonly<Record<Cap, (scope: Scope) => void>> = {
  peerConnection: (scope) => delete scope.RTCPeerConnection,
  userMedia: (scope) => delete (scope.navigator as { mediaDevices: Scope }).mediaDevices.getUserMedia,
  displayMedia: (scope) => delete (scope.navigator as { mediaDevices: Scope }).mediaDevices.getDisplayMedia,
  trackGenerator: (scope) => delete scope.MediaStreamTrackGenerator,
  trackWorker: (scope) => delete scope.VideoTrackGenerator,
  trackProcessor: (scope) => delete scope.MediaStreamTrackProcessor,
  videoFrame: (scope) => delete scope.VideoFrame,
  videoEncoder: (scope) => delete scope.VideoEncoder,
  audioEncoder: (scope) => delete scope.AudioEncoder,
  audioWorklet: (scope) => delete scope.AudioWorkletNode,
  scriptTransform: (scope) => delete scope.RTCRtpScriptTransform,
  encodedStreams: (scope) => delete (scope.RTCRtpSender as { prototype: Scope }).prototype.createEncodedStreams,
  offscreenCanvas: (scope) => delete scope.OffscreenCanvas,
  canvasCapture: (scope) => delete (scope.HTMLCanvasElement as { prototype: Scope }).prototype.captureStream,
  webAssembly: (scope) => delete scope.WebAssembly,
  webAuthn: (scope) => delete scope.PublicKeyCredential,
  sharedMemory: (scope) => delete scope.chrome,
};

const without = (...missing: Cap[]): ReturnType<typeof caps.detectCaps> => {
  const scope = webview2();
  missing.forEach((cap) => REMOVALS[cap](scope));
  return caps.detectCaps(scope);
};

const kept = new Map<string, PropertyDescriptor | undefined>();

function put(name: string, value: unknown): void {
  if (!kept.has(name)) {
    kept.set(name, Object.getOwnPropertyDescriptor(globalThis, name));
  }
  Object.defineProperty(globalThis, name, { configurable: true, writable: true, value });
  caps.forgetCaps();
}

afterEach(() => {
  for (const [name, old] of kept) {
    if (old === undefined) {
      delete (globalThis as Scope)[name];
    } else {
      Object.defineProperty(globalThis, name, old);
    }
  }
  kept.clear();
  caps.forgetCaps();
});

const picture = (stops: string[] = []): MediaStreamTrack => ({ kind: "video", stop: () => void stops.push("track") }) as unknown as MediaStreamTrack;

function worker(Made: unknown): { open: () => Worker; written: unknown[]; ended: () => number } {
  const written: unknown[] = [];
  let ended = 0;
  const open = (): Worker => {
    const page = { onmessage: null, onerror: null, terminate: () => void (ended += 1) } as unknown as Worker;
    const place = {
      VideoTrackGenerator: Made as never,
      onmessage: null as ((event: MessageEvent) => void) | null,
      postMessage: (data: unknown) => queueMicrotask(() => page.onmessage?.({ data } as MessageEvent)),
    };
    page.postMessage = ((data: unknown) => {
      written.push(data);
      place.onmessage?.({ data } as MessageEvent);
    }) as Worker["postMessage"];
    queueMicrotask(() => serve(place as never));
    return page;
  };
  return { open, written, ended: () => ended };
}

function generatorOf(write: () => Promise<void>): unknown {
  return class {
    track = picture();
    writable = { getWriter: () => ({ write }) };
  };
}

test("quand le moteur a toutes les fonctions, chaque chemin reste celui d'avant ; sans VideoTrackGenerator non plus, comme sous WebView2", () => {
  const all = caps.detectCaps(webview2());
  assert.deepEqual(caps.ENGINE_CAPS.filter((cap) => !all[cap]), []);
  for (const engine of [all, without("trackWorker", "encodedStreams"), without("trackWorker")]) {
    assert.deepEqual(caps.sinkRoutes(engine), ["generator"]);
    assert.equal(caps.effectRoute(engine), "insertable");
    assert.equal(caps.shareRoute("native", engine, true), "native");
    assert.equal(caps.shareRoute("web", engine, true), "web");
  }
});

for (const cap of caps.ENGINE_CAPS) {
  test(`une fonction retirée du moteur est vue absente, et elle seule : ${cap}`, () => {
    const found = without(cap);
    assert.deepEqual(caps.ENGINE_CAPS.filter((name) => !found[name]), [cap]);
  });
}

test("un moteur vide ne fait échouer ni la détection ni le choix des voies", () => {
  const none = caps.detectCaps({});
  assert.deepEqual(caps.ENGINE_CAPS.filter((cap) => none[cap]), []);
  assert.deepEqual(caps.sinkRoutes(none), []);
  assert.equal(caps.effectRoute(none), null);
  assert.equal(caps.shareRoute("native", none, true), null);
  assert.equal(caps.shareRoute("web", none, false), "web");
});

test("le partage descend du générateur au worker, au canevas, puis au moteur web", () => {
  assert.deepEqual(caps.sinkRoutes(without("trackGenerator")), ["worker", "canvas"]);
  assert.deepEqual(caps.sinkRoutes(without("trackGenerator", "canvasCapture")), ["worker"]);
  assert.deepEqual(caps.sinkRoutes(without("videoFrame")), []);
  assert.equal(caps.shareRoute("native", without("trackGenerator"), true), "native");
  assert.equal(caps.shareRoute("native", without("videoFrame"), true), "web");
  assert.equal(caps.shareRoute("native", without(), false), "web");
  assert.equal(caps.shareRoute("native", without("videoFrame", "displayMedia"), true), null);
});

test("le partage natif prend le générateur sans ouvrir ni worker ni canevas", async () => {
  const seen: string[] = [];
  put("VideoFrame", class {});
  put("MediaStreamTrackGenerator", class {
    writable = { getWriter: () => ({ write: async () => undefined, close: async () => undefined }) };
    stop(): void {
      seen.push("stop");
    }
  });
  put("Worker", class {
    constructor() {
      seen.push("worker");
    }
  });
  const sink = await openVideoSink(30);
  assert.equal((sink.track as unknown as { writable: unknown }).writable !== undefined, true);
  sink.close();
  assert.deepEqual(seen, ["stop"]);
});

test("sans générateur ni worker capable, le partage natif dessine dans un canevas", async () => {
  const drawn: unknown[] = [];
  const track = picture();
  put("VideoFrame", class {});
  put("Worker", class {
    constructor() {
      throw new Error("refusé");
    }
  });
  put("HTMLCanvasElement", class {
    captureStream(): void {}
  });
  put("document", {
    createElement: () => ({ width: 0, height: 0, getContext: () => ({ drawImage: (frame: unknown) => drawn.push(frame) }), captureStream: () => ({ getVideoTracks: () => [track] }) }),
  });
  const sink = await openVideoSink(30);
  assert.equal(sink.track, track);
  const frame = { displayWidth: 4, displayHeight: 2, close: () => undefined } as unknown as VideoFrame;
  sink.push(frame, () => drawn.push("rendue"));
  assert.deepEqual(drawn, [frame, "rendue"]);
});

test("sans VideoFrame, le partage natif refuse avec une phrase claire", async () => {
  put("VideoFrame", undefined);
  await assert.rejects(openVideoSink(30), /partage natif n'est pas disponible/);
});

test("le worker rend une piste, écrit les images dans l'ordre et borne la file", async () => {
  const waiting: (() => void)[] = [];
  const line = worker(generatorOf(() => new Promise((resolve) => waiting.push(resolve))));
  const sink = await workerSink(line.open);
  assert.ok(sink);
  const settled: string[] = [];
  const frames = ["a", "b"].map((name) => ({ name, close: () => settled.push(`fermée ${name}`) }) as unknown as VideoFrame);
  sink.push(frames[0], () => settled.push("a"));
  assert.equal(sink.ready(), true);
  sink.push(frames[1], () => settled.push("b"));
  assert.equal(sink.ready(), false);
  assert.deepEqual(line.written, frames);
  waiting[0]();
  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(settled, ["a"]);
  assert.equal(sink.ready(), true);
  sink.close();
  assert.equal(line.ended(), 1);
});

test("une image refusée par le worker est fermée et son crédit rendu", async () => {
  const line = worker(generatorOf(() => Promise.reject(new Error("fermé"))));
  const sink = await workerSink(line.open);
  assert.ok(sink);
  const settled: string[] = [];
  sink.push({ close: () => settled.push("fermée") } as unknown as VideoFrame, () => settled.push("rendue"));
  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(settled, ["fermée", "rendue"]);
});

test("un worker sans VideoTrackGenerator, muet ou refusé laisse la place à la voie suivante", async (t) => {
  const bare = worker(undefined);
  assert.equal(await workerSink(bare.open), null);
  assert.equal(bare.ended(), 1);
  assert.equal(await workerMakesTracks(bare.open), false);
  assert.equal(await workerMakesTracks(worker(generatorOf(async () => undefined)).open), true);
  assert.equal(
    await workerSink(() => {
      throw new Error("CSP");
    }),
    null,
  );
  t.mock.timers.enable({ apis: ["setTimeout"] });
  let ended = 0;
  const mute = workerSink(() => ({ terminate: () => void (ended += 1) }) as unknown as Worker);
  t.mock.timers.tick(WORKER_ANSWER_MS);
  assert.equal(await mute, null);
  assert.equal(ended, 1);
});

test("la sonde du worker complète le tableau, et un échec ne l'efface pas", async () => {
  put("VideoTrackGenerator", undefined);
  assert.equal((await caps.trackWorkerCaps(async () => Promise.reject(new Error("non")))).trackWorker, false);
  assert.equal((await caps.trackWorkerCaps(async () => true)).trackWorker, true);
  assert.equal(caps.engineCaps().trackWorker, true);
});

test("sans traitement d'image, l'arrière-plan est refusé avant de toucher à la caméra", async () => {
  assert.equal(caps.effectRoute(without("trackGenerator")), "canvas");
  assert.equal(caps.effectRoute(without("trackProcessor")), "canvas");
  assert.equal(caps.effectRoute(without("offscreenCanvas")), "canvas");
  assert.equal(caps.effectRoute(without("trackProcessor", "canvasCapture")), null);
  let touched = 0;
  const raw = { getVideoTracks: () => ((touched += 1), []) } as unknown as MediaStream;
  await assert.rejects(applyCameraEffect(raw, { effect: "blur", color: "#000000", image: null }, () => undefined), /arrière-plan/);
  assert.equal(touched, 0);
  assert.equal(await applyCameraEffect(raw, { effect: "none", color: "#000000", image: null }, () => undefined), raw);
});

test("sans AudioWorklet, le filtre standard du moteur reprend le micro", async () => {
  put("AudioContext", class {});
  put("AudioWorkletNode", class {});
  assert.equal(noise.workletSupported(), true);
  put("AudioWorkletNode", undefined);
  assert.equal(noise.workletSupported(), false);
  assert.equal(caps.engineCaps().audioWorklet, false);
  assert.equal(noise.effectiveNoiseMode("ai", noise.workletSupported()), "standard");
  assert.equal(noise.effectiveNoiseMode("advanced", noise.workletSupported()), "standard");
  assert.equal(await noise.denoiseMicrophone({ getAudioTracks: () => [picture()] } as unknown as MediaStream, "rnnoise"), null);
});

test("sans WebAssembly, l'IA locale cède la place au filtre spectral et le dit", () => {
  put("WebAssembly", undefined);
  assert.equal(noise.wasmSupported(), false);
  const port = { onmessage: null, postMessage: () => assert.fail("aucun module ne part") };
  noise.startRnnoise(noiseTracker, { port } as unknown as AudioWorkletNode, { sampleRate: 48_000 } as AudioContext, () => true);
  assert.equal(get(noiseStatus).phase, "fallback");
});

test("sans RTCRtpScriptTransform, l'appel chiffré n'est pas annoncé possible", () => {
  put("RTCRtpScriptTransform", class {});
  put("Worker", class {});
  assert.equal(canSealMedia(), true);
  put("RTCRtpScriptTransform", undefined);
  assert.equal(canSealMedia(), false);
});

test("le tableau copié ne porte ni adresse, ni nom, ni jeton", () => {
  const agent = "Mozilla/5.0 (Windows NT 10.0; PC-DE-LEA) AppleWebKit/537.36 Chrome/143.0.0.0 Safari/537.36 Edg/143.0.0.0 rcord-desktop https://chez-lea.example?token=abc";
  const engine = caps.engineName(agent);
  assert.equal(engine, "Chromium 143.0.0.0");
  const lines = caps.capsText(caps.detectCaps(webview2()), engine).split("\n");
  assert.equal(lines.length, caps.ENGINE_CAPS.length + 1);
  assert.equal(lines[0], "Moteur : Chromium 143.0.0.0");
  assert.ok(lines.slice(1).every((line) => /^[A-Za-zéÉ0-9. ]+ : (oui|non)$/.test(line)), lines.join("\n"));
  assert.equal(caps.engineName("Mozilla/5.0 (Macintosh) AppleWebKit/605.1.15 Version/18.2 Safari/605.1.15"), "WebKit 605.1.15");
  assert.equal(caps.engineName("Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0"), "Firefox 140.0");
  assert.equal(caps.engineName("x".repeat(50)), "Moteur inconnu");
});
