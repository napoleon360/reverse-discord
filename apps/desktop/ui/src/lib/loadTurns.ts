export type LoadTurns = Record<string, number>;

export function at<T>(_turn: number | undefined, load: () => Promise<T>): Promise<T> {
  return load();
}

export function again(turns: LoadTurns, name: string): () => void {
  return () => {
    turns[name] = (turns[name] ?? 0) + 1;
  };
}
