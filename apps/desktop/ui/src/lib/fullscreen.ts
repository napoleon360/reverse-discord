export type FullscreenMode = "off" | "native" | "window";

type Host = Pick<Document, "fullscreenElement" | "fullscreenEnabled" | "exitFullscreen">;

export class FullscreenSwitch {
  private current: FullscreenMode = "off";
  private element: HTMLElement | null = null;
  private readonly changed: (mode: FullscreenMode) => void;
  private readonly host: () => Host;

  constructor(changed: (mode: FullscreenMode) => void, host: () => Host = () => document) {
    this.changed = changed;
    this.host = host;
  }

  get mode(): FullscreenMode {
    return this.current;
  }

  async enter(element: HTMLElement): Promise<FullscreenMode> {
    this.element = element;
    const host = this.host();
    const native =
      host.fullscreenEnabled === true && typeof element.requestFullscreen === "function"
        ? await element.requestFullscreen({ navigationUI: "hide" }).then(
            () => true,
            () => false,
          )
        : false;
    return this.set(native ? "native" : "window");
  }

  async exit(): Promise<void> {
    const host = this.host();
    if (this.current === "native" && this.element !== null && host.fullscreenElement === this.element) {
      await host.exitFullscreen().then(
        () => true,
        () => false,
      );
    }
    this.set("off");
  }

  async toggle(element: HTMLElement): Promise<FullscreenMode> {
    if (this.current === "off") {
      return this.enter(element);
    }
    await this.exit();
    return this.current;
  }

  sync(): void {
    if (this.current === "native" && this.host().fullscreenElement !== this.element) {
      this.set("off");
    }
  }

  escape(event: KeyboardEvent): boolean {
    if (event.key !== "Escape" || this.current !== "window") {
      return false;
    }
    event.preventDefault();
    event.stopPropagation();
    void this.exit();
    return true;
  }

  private set(mode: FullscreenMode): FullscreenMode {
    if (mode !== this.current) {
      this.current = mode;
      this.changed(mode);
    }
    return mode;
  }
}
