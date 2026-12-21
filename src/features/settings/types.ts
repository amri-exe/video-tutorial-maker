// Bentuk data ini sama dengan struct Rust di src-tauri/src/settings.rs.

export type Language = "id" | "en";
export type Theme = "dark" | "light";
export type VoiceProviderId = "elevenlabs" | "azure";
export type PilotProviderId = "claude" | "openai";
export type MouseSpeed = "slow" | "medium" | "fast";
export type SecretId = VoiceProviderId | PilotProviderId;

export interface Settings {
  general: { language: Language; theme: Theme };
  voice: {
    activeProvider: VoiceProviderId;
    elevenlabs: { voiceId: string; modelId: string; stability: number | null; similarity: number | null };
    azure: { region: string; voiceName: string };
  };
  pilot: {
    provider: PilotProviderId | null;
    claudeModelId: string;
    openaiModelId: string;
    mouseSpeed: MouseSpeed;
    typingCps: number;
    maxSteps: number | null;
    tokenLimit: number | null;
    costLimitUsd: number | null;
    priceInputUsdPerMtok: number | null;
    priceOutputUsdPerMtok: number | null;
  };
}

export type SecretStatus = Record<SecretId, boolean>;

export type ErrorCode =
  | "missing_field"
  | "invalid_field"
  | "missing_key"
  | "unauthorized"
  | "not_found"
  | "rate_limited"
  | "http"
  | "network"
  | "io"
  | "pilot_refused"
  | "pilot_bad_reply"
  | "pilot_busy"
  | "pilot_idle"
  | "pilot_unsupported"
  | "pilot_device"
  | "pilot_plan"
  | "pilot_budget";

export interface AppError {
  code: ErrorCode;
  detail?: string;
}

export function isAppError(value: unknown): value is AppError {
  return typeof value === "object" && value !== null && typeof (value as AppError).code === "string";
}
