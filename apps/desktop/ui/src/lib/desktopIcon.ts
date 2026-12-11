import { setAppIcon } from "./desktopBridge";

export function showDesktopIcon(icon: string): void {
  void setAppIcon(icon).catch(() => undefined);
}
