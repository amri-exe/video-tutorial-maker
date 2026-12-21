import type { Backend } from "./backend";
import type { AppError, SecretStatus, Settings } from "./types";

/**
 * Tiruan mesin Rust untuk melihat tampilan di browser biasa. Hanya di memori:
 * nilai kunci tidak disimpan, dan tidak ada panggilan ke layanan luar.
 */
export const defaultSettings: Settings = {
  general: { language: "id", theme: "dark" },
  voice: {
    activeProvider: "elevenlabs",
    elevenlabs: { voiceId: "", modelId: "", stability: null, similarity: null },
    azure: { region: "", voiceName: "" },
  },
  pilot: {
    provider: null,
    claudeModelId: "",
    openaiModelId: "",
    mouseSpeed: "medium",
    typingCps: 8,
    maxSteps: null,
    tokenLimit: null,
    costLimitUsd: null,
    priceInputUsdPerMtok: null,
    priceOutputUsdPerMtok: null,
  },
};

let settings = structuredClone(defaultSettings);
const secrets: SecretStatus = { elevenlabs: false, azure: false, claude: false, openai: false };
const noNetwork: AppError = { code: "network" };

export const mockBackend: Backend = {
  loadSettings: async () => structuredClone(settings),
  saveSettings: async (next) => {
    settings = structuredClone(next);
    return structuredClone(settings);
  },
  secretStatus: async () => ({ ...secrets }),
  setSecret: async (id) => {
    secrets[id] = true;
  },
  deleteSecret: async (id) => {
    secrets[id] = false;
  },
  testConnection: () => Promise.reject(noNetwork),
  sampleVoice: () => Promise.reject(noNetwork),
};
