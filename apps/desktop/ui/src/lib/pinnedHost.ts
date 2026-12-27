export const ZONE_ANCESTOR = "data-rcord-protected-ancestor";

const HOST_STYLE: ReadonlyArray<[string, string]> = [
  ["all", "initial"],
  ["position", "fixed"],
  ["inset", "auto auto 6px 6px"],
  ["z-index", "2147483647"],
  ["display", "block"],
  ["visibility", "visible"],
  ["opacity", "1"],
  ["width", "auto"],
  ["height", "auto"],
  ["margin", "0"],
  ["padding", "0"],
  ["border", "0"],
  ["background", "transparent"],
  ["overflow", "visible"],
  ["pointer-events", "auto"],
  ["interactivity", "auto"],
  ["transform", "none"],
  ["scale", "none"],
  ["translate", "none"],
  ["rotate", "none"],
  ["filter", "none"],
  ["clip-path", "none"],
  ["mask", "none"],
  ["zoom", "1"],
  ["content-visibility", "visible"],
  ["transition", "none"],
  ["animation", "none"],
  ["contain", "none"],
];

export function pinHost(host: HTMLElement): void {
  host.setAttribute(ZONE_ANCESTOR, "");
  for (const [property, value] of HOST_STYLE) {
    host.style.setProperty(property, value, "important");
  }
}
