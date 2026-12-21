// Bentuk data ini sama dengan struct Rust di src-tauri/src/project/.

export interface ProjectSummary {
  id: string;
  name: string;
  /** Milidetik sejak 1 Januari 1970 (UTC). */
  createdAt: number;
  stepCount: number;
}

/** `ready`: audio cocok dengan naskah. `stale`: naskah atau suara berubah sejak audio dibuat. */
export type NarrationState = "ready" | "stale";

export interface Narration {
  state: NarrationState;
  durationMs: number;
  provider: string;
}

export interface Step {
  id: number;
  script: string;
  screenText: string;
  narration: Narration | null;
}
