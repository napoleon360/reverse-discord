export type Segment<T> = { value: T; label: string; hint?: string; disabled?: boolean; testid?: string };

type Pickable = { disabled?: boolean };

function usable(option: Pickable | undefined): boolean {
  return option !== undefined && option.disabled !== true;
}

function firstUsable(options: readonly Pickable[]): number {
  return options.findIndex(usable);
}

function lastUsable(options: readonly Pickable[]): number {
  for (let index = options.length - 1; index >= 0; index -= 1) {
    if (usable(options[index])) {
      return index;
    }
  }
  return -1;
}

function cycle(options: readonly Pickable[], from: number, direction: 1 | -1): number {
  const count = options.length;
  for (let step = 1; step <= count; step += 1) {
    const index = (((from + direction * step) % count) + count) % count;
    if (usable(options[index])) {
      return index;
    }
  }
  return -1;
}

export function segmentStep(options: readonly Pickable[], current: number, key: string): number | null {
  if (options.length === 0) {
    return null;
  }
  let next: number;
  switch (key) {
    case "ArrowRight":
    case "ArrowDown":
      next = cycle(options, current, 1);
      break;
    case "ArrowLeft":
    case "ArrowUp":
      next = cycle(options, current, -1);
      break;
    case "Home":
      next = firstUsable(options);
      break;
    case "End":
      next = lastUsable(options);
      break;
    case " ":
    case "Enter":
      next = usable(options[current]) ? current : -1;
      break;
    default:
      return null;
  }
  return next >= 0 ? next : null;
}

export function rovingIndex<T>(options: readonly Segment<T>[], value: T): number {
  const chosen = options.findIndex((option) => Object.is(option.value, value));
  if (chosen >= 0 && usable(options[chosen])) {
    return chosen;
  }
  return firstUsable(options);
}
