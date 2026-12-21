import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { mockPilotBackend } from "./backend.mock";
import type { Decision, PilotStatus, Plan, PlanInput, PlanReply, RunReport } from "./types";

/** Satu-satunya pintu tampilan ke mesin Rust untuk Mode Otomatis. */
export interface PilotBackend {
  makePlan(input: PlanInput): Promise<PlanReply>;
  /** Kembali segera. Kemajuan datang lewat `onStatus`. */
  run(plan: Plan): Promise<void>;
  decide(decision: Decision): Promise<void>;
  stop(): Promise<void>;
  status(): Promise<PilotStatus | null>;
  report(): Promise<RunReport | null>;
  /** Mengembalikan fungsi untuk berhenti mendengarkan. */
  onStatus(listener: (status: PilotStatus) => void): () => void;
}

const tauriBackend: PilotBackend = {
  makePlan: (masukan) => invoke("pilot_rencana_susun", { masukan }),
  run: (rencana) => invoke("pilot_jalankan", { rencana }),
  decide: (keputusan) => invoke("pilot_keputusan", { keputusan }),
  stop: () => invoke("pilot_hentikan"),
  status: () => invoke("pilot_status"),
  report: () => invoke("pilot_laporan"),
  onStatus: (listener) => {
    const unlisten = listen<PilotStatus>("pilot://status", (event) => listener(event.payload));
    return () => void unlisten.then((stop) => stop());
  },
};

export const pilotBackend: PilotBackend = isTauri() ? tauriBackend : mockPilotBackend;
