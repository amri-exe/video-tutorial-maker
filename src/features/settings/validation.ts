// Mengubah teks isian menjadi angka. Isian kosong sah (hasil null): pengguna
// boleh mengisi bertahap, dan tidak ada nilai yang diisi otomatis.

export type NumberRule = "unit" | "positiveInt" | "positiveNumber" | "typingCps";

export type Parsed = { ok: true; value: number | null } | { ok: false };

const checks: Record<NumberRule, (n: number) => boolean> = {
  unit: (n) => n >= 0 && n <= 1,
  positiveInt: (n) => Number.isInteger(n) && n > 0,
  positiveNumber: (n) => n > 0,
  typingCps: (n) => Number.isInteger(n) && n >= 1 && n <= 20,
};

/** Menerima koma sebagai tanda desimal, mis. "0,5". */
export function parseNumber(text: string, rule: NumberRule): Parsed {
  const trimmed = text.trim();
  if (trimmed === "") return { ok: true, value: null };
  if (!/^\d+([.,]\d+)?$/.test(trimmed)) return { ok: false };
  const value = Number(trimmed.replace(",", "."));
  return Number.isFinite(value) && checks[rule](value) ? { ok: true, value } : { ok: false };
}

export function numberToText(value: number | null): string {
  return value === null ? "" : String(value);
}
