// Fungsi murni untuk mengedit rencana di tampilan.

import type { Plan, PlanStep } from "./types";

export function emptyStep(): PlanStep {
  return { title: "", instruction: "", narration: "", onScreenText: "", secret: false };
}

/** Satu baris tulisan pengguna = satu langkah. Baris kosong dibuang. */
export function splitLines(text: string): string[] {
  return text
    .split(/\r?\n/)
    .map((line) => line.replace(/^\s*(?:\d+[.)]|[-*•])\s+/, "").trim())
    .filter((line) => line !== "");
}

/** Rencana dari langkah tulisan pengguna, tanpa memanggil AI. */
export function planFromLines(lines: string[]): Plan {
  return {
    steps: lines.map((line) => ({ ...emptyStep(), title: line.slice(0, 60), instruction: line })),
  };
}

export function updateStep(plan: Plan, index: number, change: Partial<PlanStep>): Plan {
  return { steps: plan.steps.map((step, at) => (at === index ? { ...step, ...change } : step)) };
}

export function removeStep(plan: Plan, index: number): Plan {
  return { steps: plan.steps.filter((_, at) => at !== index) };
}

export function moveStep(plan: Plan, index: number, offset: -1 | 1): Plan {
  const target = index + offset;
  if (target < 0 || target >= plan.steps.length) return plan;
  const steps = [...plan.steps];
  const [step] = steps.splice(index, 1);
  if (step) steps.splice(target, 0, step);
  return { steps };
}

export function addStep(plan: Plan): Plan {
  return { steps: [...plan.steps, emptyStep()] };
}

export type PlanProblem = "empty" | "missingInstruction" | "tooManySteps";

/** Masalah yang menghalangi rencana dijalankan. Sama dengan pemeriksaan di Rust. */
export function planProblem(plan: Plan, maxSteps: number | null): PlanProblem | null {
  const steps = plan.steps.filter((step) => step.title.trim() !== "" || step.instruction.trim() !== "");
  if (steps.length === 0) return "empty";
  if (steps.some((step) => !step.secret && step.instruction.trim() === "")) return "missingInstruction";
  if (maxSteps !== null && steps.length > maxSteps) return "tooManySteps";
  return null;
}
