// Bentuk data ini sama dengan struct Rust di src-tauri/src/settings.rs.

export type Language = "id" | "en";
export type Theme = "dark" | "light";
export type VoiceProviderId = "elevenlabs" | "azure";
export type PilotProviderId = "claude" | "openai";
export type MouseSpeed = "slow" | "medium" | "fast";
export type RecorderFps = 30 | 60;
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
    costLimitUsd: number | null;
  };
  recorder: { fps: RecorderFps; microphone: string | null };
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
  | "busy"
  | "not_recording"
  | "ffmpeg_missing"
  | "ffmpeg"
  | "unsupported";

export interface AppError {
  code: ErrorCode;
  detail?: string;
}

export function isAppError(value: unknown): value is AppError {
  return typeof value === "object" && value !== null && typeof (value as AppError).code === "string";
}
