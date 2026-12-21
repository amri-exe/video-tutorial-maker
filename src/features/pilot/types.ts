// Bentuk data ini sama dengan struct Rust di src-tauri/src/pilot/.

import type { AppError } from "@/features/settings/types";

export interface PlanStep {
  title: string;
  /** Apa yang dikerjakan pilot di layar. */
  instruction: string;
  narration: string;
  onScreenText: string;
  /** Pengguna mengisi sendiri (kata sandi, OTP). Layar tidak dikirim ke AI. */
  secret: boolean;
}

export interface Plan {
  steps: PlanStep[];
}

export type PlanInput = { mode: "topic"; topic: string } | { mode: "steps"; steps: string[] };

export interface Usage {
  inputTokens: number;
  outputTokens: number;
}

export interface PlanReply {
  plan: Plan;
  usage: Usage;
}

export type RunState =
  | { kind: "countdown"; seconds: number }
  | { kind: "thinking" }
  | { kind: "acting" }
  | { kind: "waitingSecret" }
  | { kind: "waitingRisky"; reason: string }
  | { kind: "waitingFailed"; reason: string; error: AppError | null }
  | { kind: "finished" }
  | { kind: "stopped" }
  | { kind: "failed"; error: AppError };

export interface PilotStatus {
  state: RunState;
  /** Mulai dari 1. 0 = belum mulai. */
  stepNumber: number;
  stepTotal: number;
  stepTitle: string;
  actions: number;
  tokensUsed: number;
  tokenLimit: number;
  costUsd: number | null;
}

export type Decision = "continue" | "retry" | "skip" | "stop";

export type StepStatus = "done" | "skipped" | "failed" | "stopped";

export interface RunReport {
  outcome: "finished" | "stopped" | "failed";
  steps: { number: number; title: string; startMs: number; endMs: number; status: StepStatus }[];
  cuts: { startMs: number; endMs: number }[];
  blurs: { startMs: number; endMs: number; area: [number, number, number, number] | null }[];
  usage: Usage;
  costUsd: number | null;
}

export function isRunning(status: PilotStatus | null): boolean {
  if (!status) return false;
  return !["finished", "stopped", "failed"].includes(status.state.kind);
}

export function isWaiting(state: RunState): boolean {
  return state.kind === "waitingSecret" || state.kind === "waitingRisky" || state.kind === "waitingFailed";
}
