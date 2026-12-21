import { describe, expect, it } from "vitest";

import { areaToText, centeredArea, formatDuration, parseArea } from "./area";

const monitor = { width: 1920, height: 1080 };

describe("area rekam", () => {
  it("menaruh area di tengah monitor", () => {
    expect(centeredArea(monitor, 1280, 720)).toEqual({ x: 320, y: 180, width: 1280, height: 720 });
  });

  it("memotong area yang lebih besar dari monitor", () => {
    expect(centeredArea({ width: 1366, height: 768 }, 1920, 1080)).toEqual({ x: 0, y: 0, width: 1366, height: 768 });
  });

  it("membulatkan ukuran ganjil ke genap", () => {
    const result = parseArea({ x: "1", y: "1", width: "801", height: "601" }, monitor);
    expect(result).toEqual({ ok: true, area: { x: 1, y: 1, width: 800, height: 600 } });
  });

  it("menerima area yang pas di tepi monitor", () => {
    const text = areaToText({ x: 640, y: 360, width: 1280, height: 720 });
    expect(parseArea(text, monitor).ok).toBe(true);
  });

  it("menandai isian yang salah", () => {
    expect(parseArea({ x: "", y: "0", width: "abc", height: "720" }, monitor)).toEqual({
      ok: false,
      fields: ["x", "width"],
    });
    expect(parseArea({ x: "1000", y: "0", width: "1280", height: "2000" }, monitor)).toEqual({
      ok: false,
      fields: ["width", "height"],
    });
    expect(parseArea({ x: "0", y: "0", width: "10", height: "720" }, monitor)).toEqual({
      ok: false,
      fields: ["width"],
    });
  });
});

describe("lama rekaman", () => {
  it("menulis menit dan detik", () => {
    expect(formatDuration(0)).toBe("00:00");
    expect(formatDuration(61_900)).toBe("01:01");
    expect(formatDuration(3_723_000)).toBe("1:02:03");
  });
});
