export type Question = { title: string; text?: string; names?: string[]; links?: { label: string; open: () => void }[]; yes: string };

export const asking = $state({ open: false, question: null as Question | null });

let settle: ((yes: boolean) => void) | undefined;

export function ask(question: Question) {
  settle?.(false);
  asking.question = question;
  asking.open = true;
  return new Promise<boolean>((resolve) => (settle = resolve));
}

export function answer(yes: boolean) {
  asking.open = false;
  settle?.(yes);
  settle = undefined;
}
