import { describe, expect, it } from "vitest";

import { numberToText, parseNumber } from "./validation";

describe("parseNumber", () => {
  it("isian kosong sah dan tidak diisi otomatis", () => {
    expect(parseNumber("", "unit")).toEqual({ ok: true, value: null });
    expect(parseNumber("   ", "positiveInt")).toEqual({ ok: true, value: null });
  });

  it("menerima titik dan koma desimal", () => {
    expect(parseNumber("0.5", "unit")).toEqual({ ok: true, value: 0.5 });
    expect(parseNumber("0,75", "unit")).toEqual({ ok: true, value: 0.75 });
    expect(parseNumber(" 1 ", "unit")).toEqual({ ok: true, value: 1 });
  });

  it("menolak nilai di luar rentang atau bukan angka", () => {
    for (const bad of ["1.5", "-0.1", "abc", "1e3", "0.5.1", "."]) {
      expect(parseNumber(bad, "unit"), bad).toEqual({ ok: false });
    }
    expect(parseNumber("0", "positiveInt")).toEqual({ ok: false });
    expect(parseNumber("2.5", "positiveInt")).toEqual({ ok: false });
    expect(parseNumber("0", "positiveNumber")).toEqual({ ok: false });
    expect(parseNumber("21", "typingCps")).toEqual({ ok: false });
  });

  it("menerima batas yang sah", () => {
    expect(parseNumber("30", "positiveInt")).toEqual({ ok: true, value: 30 });
    expect(parseNumber("2,5", "positiveNumber")).toEqual({ ok: true, value: 2.5 });
    expect(parseNumber("20", "typingCps")).toEqual({ ok: true, value: 20 });
  });
});

describe("numberToText", () => {
  it("null menjadi teks kosong", () => {
    expect(numberToText(null)).toBe("");
    expect(numberToText(0.4)).toBe("0.4");
  });
});
