const OPUS_RTPMAP = /^a=rtpmap:(\d+) opus\/48000/i;
const AUDIO_LEVEL = /^a=extmap:.*-audio-level\b/i;

function lineBreak(sdp: string): string {
  return sdp.includes("\r\n") ? "\r\n" : "\n";
}

function mergedParams(existing: string, params: Record<string, string>): string {
  const entries: Array<[string, string]> = [];
  for (const part of existing.split(";")) {
    const trimmed = part.trim();
    if (trimmed === "") {
      continue;
    }
    const at = trimmed.indexOf("=");
    const key = at === -1 ? trimmed : trimmed.slice(0, at);
    const value = at === -1 ? "" : trimmed.slice(at + 1);
    if (!(key in params)) {
      entries.push([key, value]);
    }
  }
  for (const [key, value] of Object.entries(params)) {
    entries.push([key, value]);
  }
  return entries.map(([key, value]) => (value === "" ? key : `${key}=${value}`)).join(";");
}

function patchSection(section: string[], params: Record<string, string>): string[] {
  const rtpmap = section.findIndex((line) => OPUS_RTPMAP.test(line));
  if (rtpmap === -1) {
    return section;
  }
  const payload = OPUS_RTPMAP.exec(section[rtpmap])?.[1];
  if (payload === undefined) {
    return section;
  }
  const prefix = `a=fmtp:${payload} `;
  const fmtp = section.findIndex((line) => line.startsWith(prefix) || line === `a=fmtp:${payload}`);
  const patched = [...section];
  if (fmtp === -1) {
    patched.splice(rtpmap + 1, 0, `${prefix}${mergedParams("", params)}`);
    return patched;
  }
  const current = section[fmtp].slice(Math.min(prefix.length, section[fmtp].length));
  patched[fmtp] = `${prefix}${mergedParams(current, params)}`;
  return patched;
}

export function withoutAudioLevel(sdp: string): string {
  const separator = lineBreak(sdp);
  return sdp
    .split(separator)
    .filter((line) => !AUDIO_LEVEL.test(line))
    .join(separator);
}

export function withOpusParams(
  sdp: string,
  mids: ReadonlySet<string> | null,
  params: Record<string, string>,
): string {
  const separator = lineBreak(sdp);
  const trailing = sdp.endsWith(separator);
  const lines = (trailing ? sdp.slice(0, -separator.length) : sdp).split(separator);
  const sections: string[][] = [[]];
  for (const line of lines) {
    if (line.startsWith("m=")) {
      sections.push([]);
    }
    sections[sections.length - 1].push(line);
  }
  const patched = sections.map((section, index) => {
    if (index === 0 || !section[0]?.startsWith("m=audio")) {
      return section;
    }
    const mid = section.find((line) => line.startsWith("a=mid:"))?.slice("a=mid:".length) ?? null;
    if (mids !== null && (mid === null || !mids.has(mid))) {
      return section;
    }
    return patchSection(section, params);
  });
  const joined = patched.flat().join(separator);
  return trailing ? `${joined}${separator}` : joined;
}
