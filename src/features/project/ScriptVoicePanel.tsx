import { ArrowDown, ArrowUp, Mic, Play, Square, Trash2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";
import { Card, CardHeader } from "@/components/ui/card";
import { Field } from "@/components/ui/field";
import { Input, Textarea } from "@/components/ui/input";

import { charCount, formatDuration, SCREEN_TEXT_MAX_CHARS, SCRIPT_MAX_CHARS } from "./logic";
import { StatusBadge, type ShownStatus } from "./StatusBadge";
import type { Step } from "./types";
import type { Draft } from "./useProjectEditor";

type ScriptVoicePanelProps = {
  step: Step;
  draft: Draft;
  number: number;
  isFirst: boolean;
  isLast: boolean;
  status: ShownStatus;
  /** Ada pembuatan suara yang sedang jalan (langkah ini atau lainnya). */
  generating: boolean;
  playing: boolean;
  onEdit: (patch: Partial<Pick<Draft, "script" | "screenText">>) => void;
  onGenerate: () => void;
  onPlay: () => void;
  onStop: () => void;
  onMove: (up: boolean) => void;
  onDelete: () => void;
};

/** Panel "Naskah & Suara" untuk satu langkah. */
export function ScriptVoicePanel(props: ScriptVoicePanelProps) {
  const { step, draft, number, isFirst, isLast, status, generating, playing } = props;
  const { t } = useTranslation();
  const [confirmDelete, setConfirmDelete] = useState(false);

  const chars = charCount(draft.script);
  const tooLong = chars > SCRIPT_MAX_CHARS;
  // Ketikan terbaru belum tentu sudah tersimpan, jadi tombol mengikuti isi kotak naskah.
  const canGenerate = chars > 0 && !tooLong && !generating;

  return (
    <Card className="flex flex-col gap-4">
      <CardHeader
        title={t("editor.panelTitle", { number })}
        description={t("editor.panelDescription")}
        aside={<StatusBadge status={status} />}
      />

      <Field label={t("fields.screenText")} hint={t("editor.screenTextHint")}>
        {(field) => (
          <Input
            {...field}
            value={draft.screenText}
            maxLength={SCREEN_TEXT_MAX_CHARS}
            placeholder={t("editor.screenTextPlaceholder")}
            onChange={(event) => props.onEdit({ screenText: event.target.value })}
          />
        )}
      </Field>

      <Field
        label={t("fields.script")}
        error={tooLong ? t("editor.tooLong", { max: SCRIPT_MAX_CHARS }) : undefined}
        hint={t("editor.chars", { chars, max: SCRIPT_MAX_CHARS })}
      >
        {(field) => (
          <Textarea
            {...field}
            rows={9}
            value={draft.script}
            placeholder={t("editor.scriptPlaceholder")}
            onChange={(event) => props.onEdit({ script: event.target.value })}
          />
        )}
      </Field>

      {status === "stale" && <p className="text-sm text-warning">{t("editor.staleHint")}</p>}

      <div className="flex flex-wrap items-center gap-2">
        <Button onClick={props.onGenerate} disabled={!canGenerate}>
          <Mic />
          {step.narration ? t("editor.regenerate") : t("editor.generate")}
        </Button>
        {step.narration &&
          (playing ? (
            <Button variant="outline" onClick={props.onStop}>
              <Square />
              {t("editor.stopPlay")}
            </Button>
          ) : (
            <Button variant="outline" onClick={props.onPlay} disabled={status === "busy"}>
              <Play />
              {t("editor.play")} · {formatDuration(step.narration.durationMs)}
            </Button>
          ))}
      </div>

      <div className="flex flex-wrap items-center gap-2 border-t pt-4">
        <Button variant="ghost" size="sm" onClick={() => props.onMove(true)} disabled={isFirst || generating}>
          <ArrowUp />
          {t("editor.moveUp")}
        </Button>
        <Button variant="ghost" size="sm" onClick={() => props.onMove(false)} disabled={isLast || generating}>
          <ArrowDown />
          {t("editor.moveDown")}
        </Button>
        <span className="flex-1" />
        {confirmDelete ? (
          <>
            <Button variant="ghost" size="sm" onClick={() => setConfirmDelete(false)}>
              {t("editor.cancel")}
            </Button>
            <Button variant="destructive" size="sm" onClick={props.onDelete} disabled={generating}>
              <Trash2 />
              {t("editor.deleteConfirm")}
            </Button>
          </>
        ) : (
          <Button variant="ghost" size="sm" onClick={() => setConfirmDelete(true)} disabled={generating}>
            <Trash2 />
            {t("editor.delete")}
          </Button>
        )}
      </div>
    </Card>
  );
}
