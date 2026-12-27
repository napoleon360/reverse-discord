import { readable } from "svelte/store";
import type { NameInk } from "./nameShade";

export const nameInk = readable<NameInk>(
  (color) => color,
  (set) => {
    if (typeof document === "undefined" || typeof getComputedStyle === "undefined") {
      return;
    }
    let left = false;
    let stop = (): void => undefined;
    void import("./nameSurfaces")
      .then(({ followSurfaces }) => {
        if (!left) {
          stop = followSurfaces(set);
        }
      })
      .catch(() => undefined);
    return () => {
      left = true;
      stop();
    };
  },
);
