const UNKNOWN_DEVICE = "Inconnu";

const BROWSERS: readonly (readonly [string, string])[] = [
  ["Edg/", "Edge"],
  ["EdgA/", "Edge"],
  ["EdgiOS/", "Edge"],
  ["OPR/", "Opera"],
  ["Opera", "Opera"],
  ["Firefox/", "Firefox"],
  ["FxiOS/", "Firefox"],
  ["SamsungBrowser/", "Samsung Internet"],
  ["Chromium/", "Chromium"],
  ["CriOS/", "Chrome"],
  ["Chrome/", "Chrome"],
  ["Safari/", "Safari"],
];

const SYSTEMS: readonly (readonly [string, string])[] = [
  ["Windows", "Windows"],
  ["iPhone", "iOS"],
  ["iPod", "iOS"],
  ["iPad", "iPadOS"],
  ["Android", "Android"],
  ["CrOS", "ChromeOS"],
  ["Macintosh", "macOS"],
  ["Mac OS X", "macOS"],
  ["Linux", "Linux"],
];

function detect(userAgent: string, table: readonly (readonly [string, string])[]): string | null {
  const match = table.find(([marker]) => userAgent.includes(marker));
  return match === undefined ? null : match[1];
}

export const DESKTOP_AGENT_MARKER = "rcord-desktop";

function clientOf(userAgent: string): string | null {
  if (userAgent.includes(DESKTOP_AGENT_MARKER)) {
    return "rcord Desktop";
  }
  return userAgent.startsWith("rcord-cli") ? "rcord CLI" : detect(userAgent, BROWSERS);
}

export function describeDevice(userAgent: string | null | undefined): string {
  if (typeof userAgent !== "string" || userAgent.trim() === "") {
    return UNKNOWN_DEVICE;
  }
  const parts = [clientOf(userAgent), detect(userAgent, SYSTEMS)].filter(
    (part): part is string => part !== null,
  );
  return parts.length === 0 ? UNKNOWN_DEVICE : parts.join(" · ");
}
