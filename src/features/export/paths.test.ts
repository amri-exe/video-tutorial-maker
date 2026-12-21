import { describe, expect, it } from "vitest";

import { cleanPath, defaultFileName, formatDuration, joinPath } from "./paths";

describe("path ekspor", () => {
  it("membuang tanda kutip dari Copy as path", () => {
    expect(cleanPath(' "C:\\Video\\klip satu.mp4" ')).toBe("C:\\Video\\klip satu.mp4");
    expect(cleanPath("C:\\a.mp4")).toBe("C:\\a.mp4");
  });

  it("nama berkas bawaan aman untuk Windows", () => {
    const date = new Date(2026, 11, 21);
    expect(defaultFileName('Cara: buat "akun" Gmail?', date)).toBe("Cara buat akun Gmail_2026-12-21.mp4");
    expect(defaultFileName("  ", date)).toBe("video_2026-12-21.mp4");
    expect(defaultFileName("Selesai...", date)).toBe("Selesai_2026-12-21.mp4");
  });

  it("menggabung folder sesuai pemisahnya", () => {
    expect(joinPath("C:\\Users\\amri\\Videos\\", "a.mp4")).toBe("C:\\Users\\amri\\Videos\\a.mp4");
    expect(joinPath("/home/amri/Videos", "a.mp4")).toBe("/home/amri/Videos/a.mp4");
  });

  it("menulis durasi menit:detik", () => {
    expect(formatDuration(65_400)).toBe("1:05");
  });
});
