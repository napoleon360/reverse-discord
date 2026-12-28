import type { Id, ReactionUsers } from "./api";

export function withoutReactor(listed: readonly ReactionUsers[], emoji: string, burst: boolean, userId: Id): ReactionUsers[] {
  return listed.flatMap((entry) => {
    if (entry.emoji !== emoji || (entry.burst === true) !== burst || !entry.users.some((user) => user.id === userId)) {
      return [entry];
    }
    const count = Math.max(entry.count - 1, 0);
    return count === 0 ? [] : [{ ...entry, count, users: entry.users.filter((user) => user.id !== userId) }];
  });
}
