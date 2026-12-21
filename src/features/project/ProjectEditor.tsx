import { ArrowLeft, ClipboardPaste, Mic, Plus, Square } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

import { formatDuration, needsNarration, pendingChars, totalChars, totalDurationMs } from "./logic";
import { PasteScript } from "./PasteScript";
import { ScriptVoicePanel } from "./ScriptVoicePanel";
import { shownStatus, StepList } from "./StepList";
import type { ProjectSummary } from "./types";
import { useProjectEditor } from "./useProjectEditor";

type ProjectEditorProps = { project: ProjectSummary; onBack: () => void };

/** Editor proyek: daftar langkah di kiri, panel Naskah & Suara di kanan. */
export function ProjectEditor({ project, onBack }: ProjectEditorProps) {
  const { t } = useTranslation();
  const editor = useProjectEditor(project.id);
  const [pasting, setPasting] = useState(false);
  const { steps, draft, busyId, batch, failedId, notice } = editor;

  if (!steps) {
    return <p className="p-8 text-sm text-muted-foreground">{notice?.message ?? t("app.loading")}</p>;
  }

  const generating = busyId !== null || batch !== null;
  const selectedIndex = steps.findIndex((step) => step.id === draft?.id);
  const selected = steps[selectedIndex];
  const waiting = steps.filter(needsNarration).length;

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center gap-3 border-b px-6 py-4">
        <Button variant="ghost" size="sm" onClick={onBack}>
          <ArrowLeft />
          {t("editor.back")}
        </Button>
        <h1 className="min-w-0 flex-1 truncate text-lg font-semibold">{project.name}</h1>
        <Button variant="outline" onClick={() => setPasting(true)} disabled={generating || pasting}>
          <ClipboardPaste />
          {t("editor.pasteScript")}
        </Button>
        {batch ? (
          <Button variant="outline" onClick={editor.stopGenerateAll}>
            <Square />
            {t("editor.stop")}
          </Button>
        ) : (
          <Button onClick={() => void editor.generateAll()} disabled={generating || waiting === 0}>
            <Mic />
            {t("editor.generateAll", { n: waiting })}
          </Button>
        )}
      </header>

      <div className="flex min-h-0 flex-1">
        <aside className="flex w-80 shrink-0 flex-col gap-3 overflow-y-auto border-r p-4">
          <StepList
            steps={steps}
            selectedId={pasting ? null : (draft?.id ?? null)}
            busyId={busyId}
            failedId={failedId}
            onSelect={(id) => {
              setPasting(false);
              void editor.select(id);
            }}
          />
          <Button variant="outline" onClick={() => void editor.addStep()} disabled={generating}>
            <Plus />
            {t("editor.addStep")}
          </Button>
          <p className="text-xs text-muted-foreground">
            {t("editor.totals", { chars: totalChars(steps), duration: formatDuration(totalDurationMs(steps)) })}
            <br />
            {t("editor.pending", { chars: pendingChars(steps) })}
          </p>
        </aside>

        <section className="min-w-0 flex-1 overflow-y-auto p-6">
          <div className="mx-auto flex max-w-2xl flex-col gap-4">
            {batch && (
              <p role="status" className="text-sm text-muted-foreground">
                {t("editor.batchProgress", { current: batch.done + 1, total: batch.total })}
              </p>
            )}
            {notice && (
              <p role="status" className={cn("text-sm", notice.kind === "ok" ? "text-success" : "text-destructive")}>
                {notice.message}
              </p>
            )}

            {pasting ? (
              <PasteScript
                onCancel={() => setPasting(false)}
                onPaste={(text) => {
                  setPasting(false);
                  void editor.pasteScript(text);
                }}
              />
            ) : selected && draft ? (
              <ScriptVoicePanel
                key={selected.id}
                step={selected}
                draft={draft}
                number={selectedIndex + 1}
                isFirst={selectedIndex === 0}
                isLast={selectedIndex === steps.length - 1}
                status={shownStatus(selected, busyId, failedId)}
                generating={generating}
                playing={editor.playingId === selected.id}
                onEdit={editor.edit}
                onGenerate={() => void editor.generate(selected.id)}
                onPlay={() => void editor.play(selected.id)}
                onStop={editor.stopAudio}
                onMove={(up) => void editor.moveStep(selected.id, up)}
                onDelete={() => void editor.deleteStep(selected.id)}
              />
            ) : (
              <div className="flex flex-col items-center gap-3 py-16 text-center">
                <h2 className="text-lg font-medium">{t("editor.emptyTitle")}</h2>
                <p className="max-w-sm text-sm text-muted-foreground">{t("editor.emptyBody")}</p>
              </div>
            )}
          </div>
        </section>
      </div>
    </div>
  );
}
