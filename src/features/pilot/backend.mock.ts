import type { PilotBackend } from "./backend";
import { planFromLines } from "./planEdit";
import type { Decision, PilotStatus, Plan, RunReport, RunState, StepStatus } from "./types";

/**
 * Tiruan Mode Otomatis untuk melihat tampilan di browser biasa. Tidak
 * menggerakkan mouse dan tidak memanggil layanan AI: hanya memutar keadaan.
 */
const listeners = new Set<(status: PilotStatus) => void>();
let last: PilotStatus | null = null;
let lastReport: RunReport | null = null;
let stopped = false;
let resolveDecision: ((decision: Decision) => void) | null = null;

const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

function publish(status: PilotStatus) {
  last = status;
  for (const listener of listeners) listener(status);
}

async function play(plan: Plan) {
  const base = { stepNumber: 0, stepTotal: plan.steps.length, stepTitle: "", actions: 0, tokensUsed: 0 };
  const status = (state: RunState, extra: Partial<PilotStatus> = {}): PilotStatus => ({
    ...base,
    tokenLimit: 200_000,
    costUsd: null,
    ...extra,
    state,
  });
  const statuses: StepStatus[] = [];
  for (const seconds of [3, 2, 1]) {
    publish(status({ kind: "countdown", seconds }));
    await pause(400);
  }
  let actions = 0;
  let tokens = 0;
  for (const [index, step] of plan.steps.entries()) {
    const at = { stepNumber: index + 1, stepTitle: step.title };
    if (stopped) break;
    if (step.secret) {
      publish(status({ kind: "waitingSecret" }, { ...at, actions, tokensUsed: tokens }));
      const decision = await new Promise<Decision>((resolve) => (resolveDecision = resolve));
      if (decision === "stop") break;
      statuses.push(decision === "skip" ? "skipped" : "done");
      continue;
    }
    tokens += 1800;
    publish(status({ kind: "thinking" }, { ...at, actions, tokensUsed: tokens }));
    await pause(700);
    actions += 2;
    publish(status({ kind: "acting" }, { ...at, actions, tokensUsed: tokens }));
    await pause(700);
    statuses.push("done");
  }
  const outcome = stopped ? "stopped" : "finished";
  lastReport = {
    outcome,
    steps: statuses.map((stepStatus, index) => ({
      number: index + 1,
      title: plan.steps[index]?.title ?? "",
      startMs: index * 1400,
      endMs: (index + 1) * 1400,
      status: stepStatus,
    })),
    cuts: [],
    blurs: [],
    usage: { inputTokens: tokens, outputTokens: 0 },
    costUsd: null,
  };
  publish(status({ kind: outcome }, { stepNumber: statuses.length, actions, tokensUsed: tokens }));
}

export const mockPilotBackend: PilotBackend = {
  makePlan: async (input) => {
    await pause(500);
    const lines =
      input.mode === "steps" ? input.steps : [`Buka aplikasi untuk: ${input.topic}`, "Isi kata sandi", "Tunjukkan hasilnya"];
    const plan = planFromLines(lines);
    plan.steps = plan.steps.map((step, index) => ({
      ...step,
      narration: `Contoh narasi langkah ${index + 1}.`,
      secret: input.mode === "topic" && index === 1,
    }));
    return { plan, usage: { inputTokens: 600, outputTokens: 400 } };
  },
  run: async (plan) => {
    stopped = false;
    lastReport = null;
    void play(plan);
  },
  decide: async (decision) => {
    if (decision === "stop") stopped = true;
    resolveDecision?.(decision);
    resolveDecision = null;
  },
  stop: async () => {
    stopped = true;
    resolveDecision?.("stop");
    resolveDecision = null;
  },
  status: async () => last,
  report: async () => lastReport,
  onStatus: (listener) => {
    listeners.add(listener);
    return () => listeners.delete(listener);
  },
};
