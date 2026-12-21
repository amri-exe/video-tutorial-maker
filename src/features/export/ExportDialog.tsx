import { CheckCircle2, FolderOpen, Play, X } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";
import { Field } from "@/components/ui/field";
import { Input, Select } from "@/components/ui/input";
import { isAppError } from "@/features/settings/types";

import { exportBackend } from "./backend";
import { cleanPath, defaultFileName, formatDuration, joinPath } from "./paths";
import type { ExportOutcome, ExportStep, Issue, Progress, Quality } from "./types";

type ExportDialogProps = {
  projectId: string;
  title: string;
  steps: ExportStep[];
  onClose: () => void;
};

type State =
  | { kind: "form"; issues: Issue[]; error?: string }
  | { kind: "checking" }
  | { kind: "running"; progress: Progress | null; cancelling: boolean }
  | { kind: "done"; outcome: ExportOutcome };

/** Dialog Ekspor: kualitas, lokasi, kemajuan, lalu Putar dan Buka folder. */
export function ExportDialog({ projectId, title, steps, onClose }: ExportDialogProps) {
  const { t } = useTranslation();
  const [quality, setQuality] = useState<Quality>("p1080");
  const [outputPath, setOutputPath] = useState("");
  const [writeSrt, setWriteSrt] = useState(true);
  const [state, setState] = useState<State>({ kind: "form", issues: [] });

  useEffect(() => {
    let active = true;
    exportBackend
      .defaultFolder()
      .then((folder) => {
        if (active) setOutputPath((current) => current || joinPath(folder, defaultFileName(title, new Date())));
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [title]);

  const describe = (error: unknown) =>
    isAppError(error)
      ? t(`errors.${error.code}`, { detail: error.detail, field: "", defaultValue: t("errors.unknown") })
      : t("errors.unknown");

  async function start() {
    const input = { projectId, outputPath: cleanPath(outputPath), quality, writeSrt, steps };
    setState({ kind: "checking" });
    try {
      const preflight = await exportBackend.preflight(input);
      if (!preflight.ffmpegFound) {
        setState({ kind: "form", issues: [], error: t("errors.ffmpeg_missing") });
        return;
      }
      if (preflight.issues.length > 0) {
        setState({ kind: "form", issues: preflight.issues });
        return;
      }
      setState({ kind: "running", progress: null, cancelling: false });
      const outcome = await exportBackend.start(input, (progress) =>
        setState((current) => (current.kind === "running" ? { ...current, progress } : current)),
      );
      setState({ kind: "done", outcome });
    } catch (error) {
      setState({ kind: "form", issues: [], error: describe(error) });
    }
  }

  function cancel() {
    setState((current) => (current.kind === "running" ? { ...current, cancelling: true } : current));
    void exportBackend.cancel();
  }

  const busy = state.kind === "running" || state.kind === "checking";
  const percent = state.kind === "running" ? Math.round(state.progress?.percent ?? 0) : 0;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-6">
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="export-title"
        className="w-full max-w-lg rounded-lg border bg-card p-6 shadow-xl"
      >
        <header className="mb-5 flex items-start justify-between gap-4">
          <div>
            <h2 id="export-title" className="text-lg font-semibold">
              {t("export.title")}
            </h2>
            <p className="mt-1 text-sm text-muted-foreground">{t("export.stepCount", { count: steps.length })}</p>
          </div>
          <Button variant="ghost" size="sm" onClick={onClose} disabled={busy} aria-label={t("export.close")}>
            <X />
          </Button>
        </header>

        {(state.kind === "form" || state.kind === "checking") && (
          <div className="space-y-4">
            <Field label={t("export.quality")}>
              {(props) => (
                <Select {...props} value={quality} onChange={(event) => setQuality(event.target.value as Quality)}>
                  <option value="p1080">{t("export.quality1080")}</option>
                  <option value="p720">{t("export.quality720")}</option>
                </Select>
              )}
            </Field>
            <Field label={t("export.outputPath")} hint={t("export.outputHint")}>
              {(props) => (
                <Input {...props} value={outputPath} onChange={(event) => setOutputPath(event.target.value)} />
              )}
            </Field>
            <label className="flex items-center gap-2 text-sm">
              <input type="checkbox" checked={writeSrt} onChange={(event) => setWriteSrt(event.target.checked)} />
              {t("export.writeSrt")}
            </label>

            {state.kind === "form" && state.issues.length > 0 && (
              <ul role="alert" className="space-y-1 rounded-md border border-destructive/40 p-3 text-sm text-destructive">
                {state.issues.map((issue, index) => (
                  <li key={index}>{t(`export.issues.${issue.code}`, { step: issue.step ?? "" })}</li>
                ))}
              </ul>
            )}
            {state.kind === "form" && state.error && (
              <p role="alert" className="text-sm text-destructive">
                {state.error}
              </p>
            )}

            <div className="flex justify-end gap-2 pt-2">
              <Button variant="outline" onClick={onClose} disabled={busy}>
                {t("export.close")}
              </Button>
              <Button onClick={() => void start()} disabled={busy || steps.length === 0 || !outputPath.trim()}>
                {state.kind === "checking" ? t("export.checking") : t("export.start")}
              </Button>
            </div>
          </div>
        )}

        {state.kind === "running" && (
          <div className="space-y-4">
            <p className="text-sm" role="status">
              {state.cancelling
                ? t("export.cancelling")
                : state.progress?.phase === "join"
                  ? t("export.phaseJoin", { percent })
                  : state.progress?.phase === "render"
                    ? t("export.phaseRender", { step: state.progress.step, total: state.progress.total, percent })
                    : t("export.phasePrepare")}
            </p>
            <div
              role="progressbar"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={percent}
              className="h-2 overflow-hidden rounded-full bg-muted"
            >
              <div className="h-full bg-primary transition-[width]" style={{ width: `${percent}%` }} />
            </div>
            <div className="flex justify-end">
              <Button variant="destructive" onClick={cancel} disabled={state.cancelling}>
                {t("export.cancel")}
              </Button>
            </div>
          </div>
        )}

        {state.kind === "done" && (
          <div className="space-y-4">
            <p className="flex items-center gap-2 text-sm font-medium text-success" role="status">
              <CheckCircle2 className="size-4" aria-hidden />
              {t("export.done", { duration: formatDuration(state.outcome.durationMs) })}
            </p>
            <p className="break-all text-sm text-muted-foreground">{state.outcome.outputPath}</p>
            {state.outcome.srtPath && (
              <p className="break-all text-sm text-muted-foreground">{state.outcome.srtPath}</p>
            )}
            <div className="flex justify-end gap-2 pt-2">
              <Button variant="outline" onClick={() => void exportBackend.open(state.outcome.outputPath, true)}>
                <FolderOpen />
                {t("export.openFolder")}
              </Button>
              <Button onClick={() => void exportBackend.open(state.outcome.outputPath, false)}>
                <Play />
                {t("export.play")}
              </Button>
              <Button variant="ghost" onClick={onClose}>
                {t("export.close")}
              </Button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
