import type { AppComponent, LayoutComponent } from "./appTypes";

export type GalleryShape = "one" | "two" | "three" | "four" | "many";

const SHAPES: readonly GalleryShape[] = ["one", "one", "two", "three", "four"];
const MEDIA_MAX_WIDTH = 480;
const MEDIA_MAX_HEIGHT = 350;

export function galleryShape(count: number): GalleryShape {
  return SHAPES[count] ?? "many";
}

export function layoutControls(layout: readonly LayoutComponent[]): AppComponent[] {
  return layout.flatMap((node): AppComponent[] => {
    if (node.type === "container") {
      return layoutControls(node.components);
    }
    if (node.type === "action_row") {
      return node.components;
    }
    return node.type === "section" && node.accessory.type === "button" ? [node.accessory] : [];
  });
}

export function layoutTexts(layout: readonly LayoutComponent[]): string[] {
  return layout.flatMap((node): string[] => {
    if (node.type === "container") {
      return layoutTexts(node.components);
    }
    if (node.type === "section") {
      return node.components.map((entry) => entry.content);
    }
    return node.type === "text_display" ? [node.content] : [];
  });
}

export function mediaBox(width: number | null | undefined, height: number | null | undefined): { width: number; ratio: string } | null {
  if (!width || !height || width <= 0 || height <= 0) {
    return null;
  }
  const scale = Math.min(MEDIA_MAX_WIDTH / width, MEDIA_MAX_HEIGHT / height, 1);
  return { width: Math.max(Math.round(width * scale), 1), ratio: `${width} / ${height}` };
}
