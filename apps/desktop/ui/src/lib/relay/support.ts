export type RelaySupport = { audio: boolean; video: boolean };

export const AUDIO_SAMPLE_RATE = 48_000;

export const SCREEN_AUDIO_CHANNELS = 2;

export const SCREEN_AUDIO_BITRATE = 96_000;

export function opusDecoderConfig(channels: number): AudioDecoderConfig {
  return { codec: "opus", sampleRate: AUDIO_SAMPLE_RATE, numberOfChannels: channels };
}

export const OPUS_DECODER_CONFIG: AudioDecoderConfig = opusDecoderConfig(1);

export const OPUS_ENCODER_CONFIG: AudioEncoderConfig = { ...OPUS_DECODER_CONFIG, bitrate: 32_000 };

export const SCREEN_OPUS_DECODER_CONFIG: AudioDecoderConfig = opusDecoderConfig(SCREEN_AUDIO_CHANNELS);

export const SCREEN_OPUS_ENCODER_CONFIG: AudioEncoderConfig = {
  ...SCREEN_OPUS_DECODER_CONFIG,
  bitrate: SCREEN_AUDIO_BITRATE,
};

export const VP8_DECODER_CONFIG: VideoDecoderConfig = { codec: "vp8", optimizeForLatency: true };

export function vp8EncoderConfig(
  width: number,
  height: number,
  bitrate: number,
  framerate: number,
): VideoEncoderConfig {
  return { codec: "vp8", width, height, bitrate, framerate, latencyMode: "realtime" };
}

let known: RelaySupport | null = null;
let pending: Promise<RelaySupport> | null = null;

async function audioSupported(): Promise<boolean> {
  if (
    typeof AudioEncoder !== "function" ||
    typeof AudioDecoder !== "function" ||
    typeof AudioData !== "function" ||
    typeof EncodedAudioChunk !== "function" ||
    typeof AudioContext !== "function" ||
    typeof AudioWorkletNode !== "function" ||
    typeof WebSocket !== "function"
  ) {
    return false;
  }
  try {
    const encoder = await AudioEncoder.isConfigSupported(OPUS_ENCODER_CONFIG);
    const decoder = await AudioDecoder.isConfigSupported(OPUS_DECODER_CONFIG);
    return encoder.supported === true && decoder.supported === true;
  } catch {
    return false;
  }
}

async function videoSupported(): Promise<boolean> {
  if (
    typeof VideoEncoder !== "function" ||
    typeof VideoDecoder !== "function" ||
    typeof VideoFrame !== "function" ||
    typeof EncodedVideoChunk !== "function" ||
    typeof HTMLCanvasElement !== "function" ||
    typeof HTMLCanvasElement.prototype.captureStream !== "function"
  ) {
    return false;
  }
  try {
    const encoder = await VideoEncoder.isConfigSupported(vp8EncoderConfig(1280, 720, 1_500_000, 15));
    const decoder = await VideoDecoder.isConfigSupported(VP8_DECODER_CONFIG);
    return encoder.supported === true && decoder.supported === true;
  } catch {
    return false;
  }
}

export function detectRelaySupport(): Promise<RelaySupport> {
  if (pending === null) {
    pending = (async () => {
      const audio = await audioSupported();
      const video = audio && (await videoSupported());
      known = { audio, video };
      return known;
    })();
  }
  return pending;
}

export function knownRelaySupport(): RelaySupport | null {
  return known;
}
