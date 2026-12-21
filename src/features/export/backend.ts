import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import type { ExportInput, ExportOutcome, Preflight, Progress } from "./types";

/** Satu-satunya pintu tampilan ke mesin Rust untuk urusan ekspor. */
export interface ExportBackend {
  defaultFolder(): Promise<string>;
  preflight(input: ExportInput): Promise<Preflight>;
  /** Selesai saat video jadi. Ditolak dengan `AppError` bila gagal atau dibatalkan. */
  start(input: ExportInput, onProgress: (progress: Progress) => void): Promise<ExportOutcome>;
  cancel(): Promise<void>;
  open(path: string, revealInFolder: boolean): Promise<void>;
}

const tauriBackend: ExportBackend = {
  defaultFolder: () => invoke("ekspor_folder_bawaan"),
  preflight: (masukan) => invoke("ekspor_periksa", { masukan }),
  start: async (masukan, onProgress) => {
    const unlisten = await listen<Progress>("ekspor://kemajuan", (event) => onProgress(event.payload));
    try {
      return await invoke<ExportOutcome>("ekspor_mulai", { masukan });
    } finally {
      unlisten();
    }
  },
  cancel: () => invoke("ekspor_batal"),
  open: (jalur, tampilkanDiFolder) => invoke("ekspor_buka", { jalur, tampilkanDiFolder }),
};

/** Tiruan untuk melihat tampilan di browser biasa: kemajuan palsu, tanpa berkas. */
function createMock(): ExportBackend {
  let cancelled = false;
  return {
    defaultFolder: async () => "C:\\Users\\amri\\Videos\\amrigolek Video Tutorial Maker",
    preflight: async (input) => ({
      issues: input.steps.length === 0 ? [{ code: "no_steps" }] : [],
      ffmpegFound: true,
    }),
    start: async (input, onProgress) => {
      cancelled = false;
      const total = input.steps.length;
      for (let percent = 0; percent <= 100; percent += 4) {
        if (cancelled) throw { code: "cancelled" };
        const step = Math.min(total, Math.floor((percent / 100) * total) + 1);
        onProgress({ phase: percent >= 95 ? "join" : "render", step, total, percent });
        await new Promise((resolve) => setTimeout(resolve, 120));
      }
      return {
        outputPath: input.outputPath,
        srtPath: input.writeSrt ? input.outputPath.replace(/\.mp4$/i, ".srt") : null,
        durationMs: total * 8400,
        reusedSegments: 0,
      };
    },
    cancel: async () => {
      cancelled = true;
    },
    open: async () => {},
  };
}

export const exportBackend: ExportBackend = isTauri() ? tauriBackend : createMock();
