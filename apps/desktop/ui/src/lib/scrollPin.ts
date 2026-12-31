export function pinned(bottomTop: number | null, scrollTop: number): boolean {
  return bottomTop !== null && scrollTop >= bottomTop - 1;
}
