import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { describeError } from "@/features/settings/useAction";

import { projectBackend as backend } from "./backend";
import { needsNarration } from "./logic";
import type { Step } from "./types";

const AUTOSAVE_MS = 500;

export type Draft = { id: number; script: string; screenText: string };
export type Notice = { kind: "ok" | "error"; message: string };
export type Batch = { done: number; total: number };

/**
 * Keadaan editor satu proyek: daftar langkah, naskah yang sedang diketik
 * (disimpan otomatis), pembuatan suara, dan pemutaran audio.
 */
export function useProjectEditor(projectId: string) {
  const { t } = useTranslation();
  const [steps, setSteps] = useState<Step[] | null>(null);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [busyId, setBusyId] = useState<number | null>(null);
  const [batch, setBatch] = useState<Batch | null>(null);
  const [failedId, setFailedId] = useState<number | null>(null);
  const [playingId, setPlayingId] = useState<number | null>(null);
  const [notice, setNotice] = useState<Notice | null>(null);

  // Ketikan yang belum tersimpan. Disimpan berurutan supaya balasan lama
  // tidak menimpa yang baru.
  const pending = useRef<Draft | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const saving = useRef<Promise<void>>(Promise.resolve());
  const cancelBatch = useRef(false);
  const audio = useRef<HTMLAudioElement | null>(null);

  const fail = useCallback((error: unknown) => setNotice({ kind: "error", message: describeError(t, error) }), [t]);

  const flush = useCallback(() => {
    clearTimeout(timer.current);
    const unsaved = pending.current;
    if (!unsaved) return saving.current;
    pending.current = null;
    saving.current = saving.current.then(async () => {
      try {
        setSteps(await backend.saveStep(projectId, unsaved.id, unsaved.script, unsaved.screenText));
      } catch (error) {
        fail(error);
      }
    });
    return saving.current;
  }, [projectId, fail]);

  const stopAudio = useCallback(() => {
    audio.current?.pause();
    audio.current = null;
    setPlayingId(null);
  }, []);

  useEffect(() => {
    let alive = true;
    backend
      .listSteps(projectId)
      .then((loaded) => {
        if (!alive) return;
        setSteps(loaded);
        const first = loaded[0];
        if (first) setDraft({ id: first.id, script: first.script, screenText: first.screenText });
      })
      .catch((error: unknown) => alive && fail(error));
    return () => {
      alive = false;
      cancelBatch.current = true;
      audio.current?.pause();
      void flush();
    };
  }, [projectId, fail, flush]);

  /** Menerima daftar langkah baru dan memilih satu langkah (bila ada). */
  const show = useCallback((next: Step[], selectId: number | null) => {
    setSteps(next);
    const chosen = next.find((step) => step.id === selectId) ?? next[0];
    setDraft(chosen ? { id: chosen.id, script: chosen.script, screenText: chosen.screenText } : null);
  }, []);

  /** Menyimpan ketikan, menjalankan satu perubahan, lalu menampilkan hasilnya. */
  const change = useCallback(
    async (action: () => Promise<Step[]>, pick: (next: Step[]) => number | null) => {
      await flush();
      try {
        const next = await action();
        show(next, pick(next));
        setNotice(null);
      } catch (error) {
        fail(error);
      }
    },
    [flush, show, fail],
  );

  const edit = (patch: Partial<Pick<Draft, "script" | "screenText">>) => {
    if (!draft) return;
    const next = { ...draft, ...patch };
    setDraft(next);
    pending.current = next;
    clearTimeout(timer.current);
    timer.current = setTimeout(() => void flush(), AUTOSAVE_MS);
  };

  const select = async (id: number) => {
    if (id === draft?.id) return;
    await flush();
    const fresh = await backend.listSteps(projectId).catch(() => steps ?? []);
    show(fresh, id);
  };

  const addStep = () => change(() => backend.addStep(projectId), (next) => next.at(-1)?.id ?? null);

  const pasteScript = (text: string) => {
    const before = steps?.length ?? 0;
    return change(() => backend.pasteScript(projectId, text), (next) => next[before]?.id ?? null);
  };

  const moveStep = (id: number, up: boolean) => change(() => backend.moveStep(projectId, id, up), () => id);

  const deleteStep = (id: number) => {
    if (playingId === id) stopAudio();
    const index = steps?.findIndex((step) => step.id === id) ?? 0;
    return change(() => backend.deleteStep(projectId, id), (next) => next[Math.min(index, next.length - 1)]?.id ?? null);
  };

  /** Membuat suara satu langkah. Mengembalikan `false` bila gagal. */
  const narrate = async (id: number): Promise<boolean> => {
    if (playingId === id) stopAudio();
    setBusyId(id);
    setFailedId((current) => (current === id ? null : current));
    try {
      setSteps(await backend.createNarration(projectId, id));
      return true;
    } catch (error) {
      setFailedId(id);
      fail(error);
      return false;
    } finally {
      setBusyId(null);
    }
  };

  const generate = async (id: number) => {
    await flush();
    setNotice(null);
    await narrate(id);
  };

  /** Membuat suara semua langkah yang belum siap, satu per satu. Berhenti di galat pertama. */
  const generateAll = async () => {
    await flush();
    setNotice(null);
    let queue: Step[];
    try {
      queue = (await backend.listSteps(projectId)).filter(needsNarration);
    } catch (error) {
      return fail(error);
    }
    cancelBatch.current = false;
    let done = 0;
    for (const step of queue) {
      if (cancelBatch.current) break;
      setBatch({ done, total: queue.length });
      if (!(await narrate(step.id))) {
        setBatch(null);
        return;
      }
      done += 1;
    }
    setBatch(null);
    const key = cancelBatch.current && done < queue.length ? "editor.batchStopped" : "editor.batchDone";
    setNotice({ kind: "ok", message: t(key, { done, total: queue.length }) });
  };

  const stopGenerateAll = () => {
    cancelBatch.current = true;
  };

  const play = async (id: number) => {
    stopAudio();
    try {
      const player = new Audio(`data:audio/mpeg;base64,${await backend.narrationAudio(projectId, id)}`);
      player.onended = () => setPlayingId((current) => (current === id ? null : current));
      audio.current = player;
      setPlayingId(id);
      await player.play();
    } catch (error) {
      stopAudio();
      fail(error);
    }
  };

  return {
    steps,
    draft,
    busyId,
    batch,
    failedId,
    playingId,
    notice,
    edit,
    select,
    addStep,
    pasteScript,
    moveStep,
    deleteStep,
    generate,
    generateAll,
    stopGenerateAll,
    play,
    stopAudio,
  };
}

export type ProjectEditorState = ReturnType<typeof useProjectEditor>;
