import { describe, expect, it } from "vitest";

import {
  charCount,
  formatDuration,
  needsNarration,
  paragraphCount,
  pendingChars,
  stepStatus,
  totalChars,
  totalDurationMs,
} from "./logic";
import type { Step } from "./types";

function step(script: string, state?: "ready" | "stale", durationMs = 1000): Step {
  return { id: 1, script, screenText: "", narration: state ? { state, durationMs, provider: "elevenlabs" } : null };
}

describe("status langkah", () => {
  it("mengikuti naskah dan narasi", () => {
    expect(stepStatus(step("  "))).toBe("empty");
    expect(stepStatus(step("Halo"))).toBe("none");
    expect(stepStatus(step("Halo", "ready"))).toBe("ready");
    expect(stepStatus(step("Halo", "stale"))).toBe("stale");
    // Naskah dikosongkan setelah suara ada: suara lama tetap terlihat usang.
    expect(stepStatus(step("", "stale"))).toBe("stale");
  });

  it("Buat semua hanya mengerjakan yang belum siap dan punya naskah", () => {
    expect(needsNarration(step("Halo"))).toBe(true);
    expect(needsNarration(step("Halo", "stale"))).toBe(true);
    expect(needsNarration(step("Halo", "ready"))).toBe(false);
    expect(needsNarration(step("   "))).toBe(false);
    expect(needsNarration(step("", "stale"))).toBe(false);
  });
});

describe("hitungan", () => {
  it("menghitung huruf tanpa spasi ujung", () => {
    expect(charCount("  Halo dunia \n")).toBe(10);
    expect(charCount("é👍")).toBe(2);
  });

  it("menjumlah huruf dan durasi proyek", () => {
    const steps = [step("Satu", "ready", 1500), step("Dua!", "stale", 2500), step("Tiga."), step("")];
    expect(totalChars(steps)).toBe(13);
    expect(pendingChars(steps)).toBe(9);
    expect(totalDurationMs(steps)).toBe(4000);
  });

  it("menulis durasi sebagai menit:detik", () => {
    expect(formatDuration(0)).toBe("0:00");
    expect(formatDuration(9400)).toBe("0:09");
    expect(formatDuration(83400)).toBe("1:23");
  });

  it("menghitung paragraf seperti Rust", () => {
    expect(paragraphCount("A.\r\nB.\r\n\r\n   \r\nC.\n\n\nD.\n")).toBe(3);
    expect(paragraphCount(" \n\n ")).toBe(0);
    expect(paragraphCount("Satu baris")).toBe(1);
  });
});
