export function tabTarget(count: number, current: number, key: string): number | null {
  if (count === 0) {
    return null;
  }
  const from = Math.max(0, Math.min(current, count - 1));
  switch (key) {
    case "ArrowRight":
    case "ArrowDown":
      return (from + 1) % count;
    case "ArrowLeft":
    case "ArrowUp":
      return (from - 1 + count) % count;
    case "Home":
      return 0;
    case "End":
      return count - 1;
    default:
      return null;
  }
}
