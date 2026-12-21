import type { Step } from "./types";

/** Batas naskah satu langkah. Sama dengan `SCRIPT_MAX_CHARS` di Rust. */
export const SCRIPT_MAX_CHARS = 5000;
export const SCREEN_TEXT_MAX_CHARS = 200;

/** `empty`: naskah kosong. `none`: belum ada suara. */
export type StepStatus = "empty" | "none" | "ready" | "stale";

export function stepStatus(step: Step): StepStatus {
  if (step.narration) return step.narration.state;
  return step.script.trim() === "" ? "empty" : "none";
}

/** Langkah yang dikerjakan "Buat semua": ada naskah, dan suaranya belum ada atau usang. */
export function needsNarration(step: Step): boolean {
  return step.script.trim() !== "" && step.narration?.state !== "ready";
}

/** Jumlah huruf yang dikirim ke layanan suara (spasi di ujung tidak dihitung). */
export function charCount(script: string): number {
  return [...script.trim()].length;
}

export function totalChars(steps: Step[]): number {
  return steps.reduce((sum, step) => sum + charCount(step.script), 0);
}

/** Huruf yang akan dipakai bila "Buat semua" ditekan sekarang. */
export function pendingChars(steps: Step[]): number {
  return totalChars(steps.filter(needsNarration));
}

export function totalDurationMs(steps: Step[]): number {
  return steps.reduce((sum, step) => sum + (step.narration?.durationMs ?? 0), 0);
}

/** 83400 → "1:23". */
export function formatDuration(ms: number): string {
  const seconds = Math.max(0, Math.round(ms / 1000));
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

/** Jumlah paragraf (dipisah baris kosong). Sama dengan `split_paragraphs` di Rust. */
export function paragraphCount(text: string): number {
  return text.split(/\r?\n[ \t]*(?:\r?\n[ \t]*)+/).filter((part) => part.trim() !== "").length;
}
