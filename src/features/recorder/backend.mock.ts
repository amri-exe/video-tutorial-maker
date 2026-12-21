import type { RecorderBackend } from "./backend";
import { idleStatus, type RecorderStatus } from "./types";

/** Tiruan perekam untuk melihat tampilan di browser biasa. Tidak merekam apa pun. */
let status: RecorderStatus = idleStatus;
const listeners = new Set<(status: RecorderStatus) => void>();

function set(next: RecorderStatus) {
  status = next;
  listeners.forEach((listener) => listener(next));
}

export const mockRecorderBackend: RecorderBackend = {
  sources: async () => ({
    monitors: [
      { index: 0, name: "\\\\.\\DISPLAY1", width: 1920, height: 1080, primary: true },
      { index: 1, name: "\\\\.\\DISPLAY2", width: 2560, height: 1440, primary: false },
    ],
    microphones: [{ id: "tiruan", name: "Mikrofon tiruan" }],
  }),
  start: async () => {
    set({ ...idleStatus, state: "starting" });
    setTimeout(() => {
      if (status.state === "starting") set({ ...idleStatus, state: "recording", startedAtMs: Date.now() });
    }, 400);
    return status;
  },
  stop: async () => {
    const startedAtMs = status.startedAtMs ?? Date.now();
    set({ ...status, state: "stopping" });
    setTimeout(() => {
      set({
        ...idleStatus,
        state: "done",
        startedAtMs,
        durationMs: Date.now() - startedAtMs,
        path: "C:\\Users\\contoh\\Videos\\amrigolek Video Tutorial Maker\\rekaman-tiruan.mp4",
      });
    }, 400);
    return status;
  },
  status: async () => status,
  onStatus: async (listener) => {
    listeners.add(listener);
    return () => listeners.delete(listener);
  },
};
