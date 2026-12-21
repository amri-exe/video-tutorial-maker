import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { mockRecorderBackend } from "./backend.mock";
import type { RecordOptions, RecorderStatus, Sources } from "./types";

/** Pintu tampilan ke perekam di mesin Rust. */
export interface RecorderBackend {
  sources(): Promise<Sources>;
  /** Kembali setelah FFmpeg dijalankan; status berikutnya datang lewat `onStatus`. */
  start(options: RecordOptions): Promise<RecorderStatus>;
  stop(): Promise<RecorderStatus>;
  status(): Promise<RecorderStatus>;
  /** Mengembalikan fungsi untuk berhenti mendengarkan. */
  onStatus(listener: (status: RecorderStatus) => void): Promise<() => void>;
}

const tauriBackend: RecorderBackend = {
  sources: () => invoke("perekam_sumber"),
  start: (opsi) => invoke("perekam_mulai", { opsi }),
  stop: () => invoke("perekam_henti"),
  status: () => invoke("perekam_status"),
  onStatus: (listener) => listen<RecorderStatus>("perekam://status", (event) => listener(event.payload)),
};

export const recorderBackend: RecorderBackend = isTauri() ? tauriBackend : mockRecorderBackend;
