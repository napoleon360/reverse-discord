export type ShareFailure = { text: string; kind: string | null };

export type ShareFailureSink = "picker" | "banner";

export class ShareFailureRoute {
  private holders = 0;
  private held: ShareFailure | null = null;

  hold(): () => void {
    this.holders += 1;
    let released = false;
    return () => {
      if (released) {
        return;
      }
      released = true;
      this.holders -= 1;
      if (this.holders === 0) {
        this.held = null;
      }
    };
  }

  holding(): boolean {
    return this.holders > 0;
  }

  route(failure: ShareFailure): ShareFailureSink {
    if (this.holders > 0) {
      this.held = failure;
      return "picker";
    }
    return "banner";
  }

  take(): ShareFailure | null {
    const failure = this.held;
    this.held = null;
    return failure;
  }

  clear(): void {
    this.held = null;
  }
}
