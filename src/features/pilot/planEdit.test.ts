import { describe, expect, it } from "vitest";

import { addStep, emptyStep, moveStep, planFromLines, planProblem, removeStep, splitLines, updateStep } from "./planEdit";
import type { Plan } from "./types";

const plan = (...titles: string[]): Plan => ({
  steps: titles.map((title) => ({ ...emptyStep(), title, instruction: `do ${title}` })),
});
const titles = (value: Plan) => value.steps.map((step) => step.title);

describe("planEdit", () => {
  it("memecah tulisan per baris dan membuang nomor", () => {
    expect(splitLines("1. Buka Notepad\n\n2) Ketik salam\n- Simpan\n   \nTutup")).toEqual([
      "Buka Notepad",
      "Ketik salam",
      "Simpan",
      "Tutup",
    ]);
    expect(splitLines("  \n")).toEqual([]);
  });

  it("membuat rencana dari baris tanpa AI", () => {
    const made = planFromLines(["Buka Notepad"]);
    expect(made.steps[0]).toEqual({ ...emptyStep(), title: "Buka Notepad", instruction: "Buka Notepad" });
  });

  it("mengubah, menghapus, menambah, dan memindah langkah tanpa mengubah aslinya", () => {
    const original = plan("a", "b", "c");
    expect(updateStep(original, 1, { secret: true }).steps[1]?.secret).toBe(true);
    expect(original.steps[1]?.secret).toBe(false);
    expect(titles(removeStep(original, 0))).toEqual(["b", "c"]);
    expect(addStep(original).steps).toHaveLength(4);
    expect(titles(moveStep(original, 0, 1))).toEqual(["b", "a", "c"]);
    expect(titles(moveStep(original, 2, -1))).toEqual(["a", "c", "b"]);
    expect(moveStep(original, 0, -1)).toBe(original);
    expect(moveStep(original, 2, 1)).toBe(original);
  });

  it("menemukan masalah rencana", () => {
    expect(planProblem({ steps: [] }, 10)).toBe("empty");
    expect(planProblem({ steps: [emptyStep()] }, 10)).toBe("empty");
    expect(planProblem({ steps: [{ ...emptyStep(), title: "Judul saja" }] }, 10)).toBe("missingInstruction");
    expect(planProblem({ steps: [{ ...emptyStep(), title: "Kata sandi", secret: true }] }, 10)).toBeNull();
    expect(planProblem(plan("a", "b", "c"), 2)).toBe("tooManySteps");
    expect(planProblem(plan("a", "b"), 2)).toBeNull();
    expect(planProblem(plan("a", "b", "c"), null)).toBeNull();
  });
});
