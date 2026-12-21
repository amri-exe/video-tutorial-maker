// Bentuk data ini sama dengan struct Rust di src-tauri/src/recorder/.

import type { AppError, RecorderFps } from "@/features/settings/types";

export interface Monitor {
  /** Nomor monitor untuk perekam. */
  index: number;
  name: string;
  width: number;
  height: number;
  primary: boolean;
}

export interface Microphone {
  id: string;
  name: string;
}

export interface Sources {
  monitors: Monitor[];
  microphones: Microphone[];
}

/** Area di dalam satu monitor, dihitung dari pojok kiri atas monitor. */
export interface Area {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface RecordOptions {
  monitor: number;
  /** null = layar penuh. */
  area: Area | null;
  /** null = tanpa mikrofon. */
  microphone: string | null;
  fps: RecorderFps;
}

export type RecorderPhase = "idle" | "starting" | "recording" | "stopping" | "done" | "failed";

export interface RecorderStatus {
  state: RecorderPhase;
  startedAtMs: number | null;
  durationMs: number | null;
  path: string | null;
  error: AppError | null;
}

export const idleStatus: RecorderStatus = {
  state: "idle",
  startedAtMs: null,
  durationMs: null,
  path: null,
  error: null,
};

export function isActive(state: RecorderPhase): boolean {
  return state === "starting" || state === "recording" || state === "stopping";
}
