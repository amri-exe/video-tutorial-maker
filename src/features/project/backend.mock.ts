import type { AppError } from "@/features/settings/types";

import type { ProjectBackend } from "./backend";
import type { ProjectSummary, Step } from "./types";

/**
 * Tiruan mesin Rust untuk melihat tampilan di browser biasa. Hanya di memori.
 * "Buat suara" tidak memanggil layanan: langkah langsung ditandai siap dengan
 * durasi perkiraan, dan tidak ada audio yang bisa diputar.
 */
type MockStep = Step & { voiced: string | null };

const projects: ProjectSummary[] = [];
const stepsOf = new Map<string, MockStep[]>();
let nextId = 1;

const fail = (code: AppError["code"], detail?: string): Promise<never> => Promise.reject({ code, detail });

function view(project: string): Step[] {
  return (stepsOf.get(project) ?? []).map(({ voiced, ...step }) => ({
    ...step,
    narration: step.narration && { ...step.narration, state: voiced === step.script.trim() ? "ready" : "stale" },
  }));
}

function find(project: string, id: number): MockStep | undefined {
  return stepsOf.get(project)?.find((step) => step.id === id);
}

export const mockProjectBackend: ProjectBackend = {
  listProjects: async () =>
    projects.map((project) => ({ ...project, stepCount: stepsOf.get(project.id)?.length ?? 0 })).reverse(),
  createProject: async (name) => {
    if (name.trim() === "") return fail("missing_field", "projectName");
    const project = { id: `p${nextId++}`, name: name.trim(), createdAt: Date.now(), stepCount: 0 };
    projects.push(project);
    stepsOf.set(project.id, []);
    return project;
  },
  listSteps: async (project) => view(project),
  addStep: async (project) => {
    stepsOf.get(project)?.push({ id: nextId++, script: "", screenText: "", narration: null, voiced: null });
    return view(project);
  },
  saveStep: async (project, id, script, screenText) => {
    const step = find(project, id);
    if (!step) return fail("invalid_field", "step");
    Object.assign(step, { script, screenText: screenText.trim() });
    return view(project);
  },
  deleteStep: async (project, id) => {
    stepsOf.set(project, (stepsOf.get(project) ?? []).filter((step) => step.id !== id));
    return view(project);
  },
  moveStep: async (project, id, up) => {
    const steps = stepsOf.get(project) ?? [];
    const from = steps.findIndex((step) => step.id === id);
    const to = up ? from - 1 : from + 1;
    const moved = steps[from];
    const other = steps[to];
    if (moved && other) {
      steps[from] = other;
      steps[to] = moved;
    }
    return view(project);
  },
  pasteScript: async (project, text) => {
    const paragraphs = text
      .split(/\r?\n[ \t]*(?:\r?\n[ \t]*)+/)
      .map((part) => part.trim().replace(/\s*\r?\n\s*/g, " "))
      .filter((part) => part !== "");
    if (paragraphs.length === 0) return fail("missing_field", "script");
    for (const script of paragraphs) {
      stepsOf.get(project)?.push({ id: nextId++, script, screenText: "", narration: null, voiced: null });
    }
    return view(project);
  },
  createNarration: async (project, id) => {
    const step = find(project, id);
    if (!step) return fail("invalid_field", "step");
    const text = step.script.trim();
    if (text === "") return fail("missing_field", "script");
    await new Promise((resolve) => setTimeout(resolve, 400));
    step.voiced = text;
    step.narration = { state: "ready", durationMs: [...text].length * 65, provider: "elevenlabs" };
    return view(project);
  },
  narrationAudio: () => fail("network"),
};
