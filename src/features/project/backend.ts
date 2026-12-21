import { invoke, isTauri } from "@tauri-apps/api/core";

import { mockProjectBackend } from "./backend.mock";
import type { ProjectSummary, Step } from "./types";

/**
 * Pintu tampilan ke mesin Rust untuk proyek, langkah, dan narasi. Perintah
 * yang mengubah langkah mengembalikan daftar langkah terbaru.
 */
export interface ProjectBackend {
  listProjects(): Promise<ProjectSummary[]>;
  createProject(name: string): Promise<ProjectSummary>;
  listSteps(project: string): Promise<Step[]>;
  addStep(project: string): Promise<Step[]>;
  saveStep(project: string, id: number, script: string, screenText: string): Promise<Step[]>;
  deleteStep(project: string, id: number): Promise<Step[]>;
  moveStep(project: string, id: number, up: boolean): Promise<Step[]>;
  /** Tiap paragraf (dipisah baris kosong) menjadi satu langkah baru. */
  pasteScript(project: string, text: string): Promise<Step[]>;
  /** Membuat suara satu langkah dengan penyedia aktif di Pengaturan. */
  createNarration(project: string, id: number): Promise<Step[]>;
  /** Audio MP3 dalam base64. */
  narrationAudio(project: string, id: number): Promise<string>;
}

const tauriBackend: ProjectBackend = {
  listProjects: () => invoke("proyek_daftar"),
  createProject: (nama) => invoke("proyek_buat", { nama }),
  listSteps: (proyek) => invoke("langkah_daftar", { proyek }),
  addStep: (proyek) => invoke("langkah_tambah", { proyek }),
  saveStep: (proyek, id, naskah, teksLayar) => invoke("langkah_simpan", { proyek, id, naskah, teksLayar }),
  deleteStep: (proyek, id) => invoke("langkah_hapus", { proyek, id }),
  moveStep: (proyek, id, naik) => invoke("langkah_pindah", { proyek, id, naik }),
  pasteScript: (proyek, teks) => invoke("naskah_tempel", { proyek, teks }),
  createNarration: (proyek, id) => invoke("narasi_buat", { proyek, id }),
  narrationAudio: (proyek, id) => invoke("narasi_audio", { proyek, id }),
};

// Di luar jendela Tauri (mis. `npm run dev` di browser) dipakai tiruan di memori.
export const projectBackend: ProjectBackend = isTauri() ? tauriBackend : mockProjectBackend;
