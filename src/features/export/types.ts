/** Cermin struktur Rust di `src-tauri/src/export/`. */

export type Quality = "p1080" | "p720";

export interface BlurRegion {
  x: number;
  y: number;
  width: number;
  height: number;
  startMs: number;
  endMs: number;
}

export interface ExportStep {
  title: string;
  /** Klip MP4 dari perekam. Kosong = kartu judul. */
  clipPath?: string | null;
  /** Audio narasi dari suara AI. */
  narrationPath?: string | null;
  /** Teks naskah: caption di bawah dan baris subtitle. */
  caption?: string;
  /** Teks judul di kiri atas. */
  onScreenText?: string;
  blurRegions?: BlurRegion[];
}

export interface ExportInput {
  projectId: string;
  outputPath: string;
  quality: Quality;
  writeSrt: boolean;
  steps: ExportStep[];
}

export type IssueCode =
  | "no_steps"
  | "empty_step"
  | "clip_missing"
  | "narration_missing"
  | "blur_invalid"
  | "output_invalid";

export interface Issue {
  code: IssueCode;
  /** Nomor langkah, dihitung dari 1. */
  step?: number;
}

export interface Preflight {
  issues: Issue[];
  ffmpegFound: boolean;
}

export interface Progress {
  phase: "prepare" | "render" | "join";
  step: number;
  total: number;
  percent: number;
}

export interface ExportOutcome {
  outputPath: string;
  srtPath: string | null;
  durationMs: number;
  reusedSegments: number;
}
