import { invoke, isTauri } from "@tauri-apps/api/core";

import { mockBackend } from "./backend.mock";
import type { SecretId, SecretStatus, Settings, VoiceProviderId } from "./types";

/** Satu-satunya pintu tampilan ke mesin Rust untuk urusan Pengaturan. */
export interface Backend {
  loadSettings(): Promise<Settings>;
  saveSettings(settings: Settings): Promise<Settings>;
  secretStatus(): Promise<SecretStatus>;
  setSecret(id: SecretId, value: string): Promise<void>;
  deleteSecret(id: SecretId): Promise<void>;
  testConnection(id: SecretId): Promise<void>;
  /** Mengembalikan audio MP3 dalam base64. */
  sampleVoice(id: VoiceProviderId, text: string): Promise<string>;
}

const tauriBackend: Backend = {
  loadSettings: () => invoke("pengaturan_muat"),
  saveSettings: (pengaturan) => invoke("pengaturan_simpan", { pengaturan }),
  secretStatus: () => invoke("kunci_status"),
  setSecret: (penyedia, nilai) => invoke("kunci_simpan", { penyedia, nilai }),
  deleteSecret: (penyedia) => invoke("kunci_hapus", { penyedia }),
  testConnection: (penyedia) => invoke("koneksi_uji", { penyedia }),
  sampleVoice: (penyedia, teks) => invoke("suara_coba", { penyedia, teks }),
};

// Di luar jendela Tauri (mis. `npm run dev` di browser) dipakai tiruan di memori.
export const backend: Backend = isTauri() ? tauriBackend : mockBackend;
