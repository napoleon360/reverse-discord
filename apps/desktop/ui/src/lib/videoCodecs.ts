export type VideoCodecName = "av1" | "vp9" | "h265" | "h264" | "vp8";

export type CodecSupport = { send: VideoCodecName[]; receive: VideoCodecName[] };

export type CodecCapability = { mimeType: string; scalabilityModes?: string[] };

export type EncoderKind = "gpu" | "cpu";

export type EncoderReport = {
  encoderImplementation?: unknown;
  powerEfficientEncoder?: unknown;
};

export const CODEC_PREFERENCE: readonly VideoCodecName[] = ["av1", "vp9", "h265", "h264", "vp8"];

const MIMES: Record<VideoCodecName, string> = {
  av1: "video/av1",
  vp9: "video/vp9",
  h265: "video/h265",
  h264: "video/h264",
  vp8: "video/vp8",
};

const LABELS: Record<VideoCodecName, string> = {
  av1: "AV1",
  vp9: "VP9",
  h265: "H.265",
  h264: "H.264",
  vp8: "VP8",
};

const RTX = "video/rtx";
const HARDWARE = /nvenc|nvdec|amf|qsv|quicksync|mediafoundation|videotoolbox|vaapi|v4l2|d3d11|dxva|mft|hardware|mediacodec/i;
const SOFTWARE = /libvpx|openh264|libaom|dav1d|svt|ffmpeg|software|fallback/i;

export function codecOf(mimeType: string): VideoCodecName | null {
  const lowered = mimeType.toLowerCase();
  return CODEC_PREFERENCE.find((codec) => MIMES[codec] === lowered) ?? null;
}

export function codecMime(codec: VideoCodecName): string {
  return MIMES[codec];
}

export function codecLabel(codec: VideoCodecName | string | null): string {
  if (codec === null) {
    return "—";
  }
  const known = CODEC_PREFERENCE.find((entry) => entry === codec) ?? codecOf(codec);
  return known === null ? codec : LABELS[known];
}

export function listedCodecs(capabilities: readonly CodecCapability[] | null | undefined): VideoCodecName[] {
  const present = new Set((capabilities ?? []).map((capability) => codecOf(capability.mimeType)));
  return CODEC_PREFERENCE.filter((codec) => present.has(codec));
}

export const SIMULCAST_SEND: readonly VideoCodecName[] = ["h264", "vp8"];

export function codecSupport(
  sendable: readonly CodecCapability[] | null | undefined,
  receivable: readonly CodecCapability[] | null | undefined,
  smooth: ReadonlySet<VideoCodecName> | null = null,
): CodecSupport {
  const encoders = listedCodecs(sendable).filter((codec) => SIMULCAST_SEND.includes(codec));
  const usable = smooth === null ? encoders : encoders.filter((codec) => codec === "vp8" || smooth.has(codec));
  return { send: usable, receive: listedCodecs(receivable) };
}

export function bestCodec(support: CodecSupport): VideoCodecName {
  return support.send[0] ?? "vp8";
}

export function orderedCapabilities<T extends CodecCapability>(
  capabilities: readonly T[],
  allowed: readonly VideoCodecName[],
  first: VideoCodecName | null,
): T[] {
  const order = first !== null && allowed.includes(first) ? [first, ...allowed.filter((codec) => codec !== first)] : [...allowed];
  const media = order.flatMap((codec) => capabilities.filter((capability) => codecOf(capability.mimeType) === codec));
  const repair = capabilities.filter((capability) => capability.mimeType.toLowerCase() === RTX);
  return media.length === 0 ? [] : [...media, ...repair];
}

export function supportsSingleLayerModes(capabilities: readonly CodecCapability[] | null | undefined): boolean {
  return (capabilities ?? []).some((capability) => capability.scalabilityModes?.includes("L1T1") === true);
}

export function encoderKind(report: EncoderReport): EncoderKind | null {
  if (report.powerEfficientEncoder === true) {
    return "gpu";
  }
  const name = typeof report.encoderImplementation === "string" ? report.encoderImplementation : "";
  if (HARDWARE.test(name)) {
    return "gpu";
  }
  if (report.powerEfficientEncoder === false || SOFTWARE.test(name)) {
    return "cpu";
  }
  return null;
}

export function encoderLabel(kind: EncoderKind | null): string {
  return kind === "gpu" ? "Carte graphique (matériel)" : kind === "cpu" ? "Processeur (logiciel)" : "Inconnu";
}
