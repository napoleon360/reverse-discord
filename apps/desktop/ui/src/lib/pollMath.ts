export function pollShare(votes: number, voters: number): number {
  if (voters <= 0 || votes <= 0) {
    return 0;
  }
  return Math.min(100, Math.round((votes * 100) / voters));
}

export function pollDraftError(question: string, answers: string[]): string | null {
  const asked = question.trim();
  if (asked === "" || Array.from(asked).length > 300) {
    return "La question doit compter de 1 à 300 caractères.";
  }
  const filled = answers.map((answer) => answer.trim()).filter((answer) => answer !== "");
  if (filled.length < 2 || filled.length > 10) {
    return "Un sondage propose de 2 à 10 réponses.";
  }
  if (filled.some((answer) => Array.from(answer).length > 55)) {
    return "Chaque réponse compte au plus 55 caractères.";
  }
  if (new Set(filled).size !== filled.length) {
    return "Les réponses doivent être différentes.";
  }
  return null;
}
