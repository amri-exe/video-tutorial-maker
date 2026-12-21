import { Film, Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Field } from "@/components/ui/field";
import { Input, Textarea } from "@/components/ui/input";
import { ExportDialog } from "@/features/export/ExportDialog";
import { cleanPath } from "@/features/export/paths";
import type { ExportStep } from "@/features/export/types";

type Draft = { id: number; title: string; clipPath: string; narrationPath: string; caption: string; onScreenText: string };

const emptyDraft = (id: number): Draft => ({ id, title: "", clipPath: "", narrationPath: "", caption: "", onScreenText: "" });

/**
 * Layar sementara untuk mencoba ekspor sebelum editor proyek ada: langkah
 * diisi tangan (path klip, path narasi, teks). Setelah editor jadi, editor
 * yang membuka `ExportDialog` dengan langkah dari proyek, dan layar ini dihapus.
 */
export function ExportScreen() {
  const { t } = useTranslation();
  const [title, setTitle] = useState("");
  const [drafts, setDrafts] = useState<Draft[]>([emptyDraft(1)]);
  const [nextId, setNextId] = useState(2);
  const [open, setOpen] = useState(false);

  const update = (id: number, patch: Partial<Draft>) =>
    setDrafts((current) => current.map((draft) => (draft.id === id ? { ...draft, ...patch } : draft)));

  const steps: ExportStep[] = drafts.map((draft, index) => ({
    title: draft.title.trim() || t("export.manual.stepTitle", { number: index + 1 }),
    clipPath: cleanPath(draft.clipPath) || null,
    narrationPath: cleanPath(draft.narrationPath) || null,
    caption: draft.caption,
    onScreenText: draft.onScreenText,
  }));

  return (
    <div className="mx-auto flex max-w-3xl flex-col gap-5 p-8">
      <header className="flex items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold">{t("export.manual.title")}</h1>
          <p className="mt-1 text-sm text-muted-foreground">{t("export.manual.intro")}</p>
        </div>
        <Badge>{t("export.manual.temporary")}</Badge>
      </header>

      <Field label={t("export.manual.videoTitle")}>
        {(props) => <Input {...props} value={title} onChange={(event) => setTitle(event.target.value)} />}
      </Field>

      {drafts.map((draft, index) => (
        <Card key={draft.id} className="space-y-3">
          <div className="flex items-center justify-between">
            <h2 className="text-base font-semibold">{t("export.manual.stepTitle", { number: index + 1 })}</h2>
            <Button
              variant="ghost"
              size="sm"
              disabled={drafts.length === 1}
              aria-label={t("export.manual.removeStep")}
              onClick={() => setDrafts((current) => current.filter((item) => item.id !== draft.id))}
            >
              <Trash2 />
            </Button>
          </div>
          <Field label={t("export.manual.clipPath")} hint={t("export.manual.clipHint")}>
            {(props) => (
              <Input {...props} value={draft.clipPath} onChange={(event) => update(draft.id, { clipPath: event.target.value })} />
            )}
          </Field>
          <Field label={t("export.manual.narrationPath")} hint={t("export.manual.narrationHint")}>
            {(props) => (
              <Input
                {...props}
                value={draft.narrationPath}
                onChange={(event) => update(draft.id, { narrationPath: event.target.value })}
              />
            )}
          </Field>
          <Field label={t("export.manual.onScreenText")}>
            {(props) => (
              <Input
                {...props}
                value={draft.onScreenText}
                onChange={(event) => update(draft.id, { onScreenText: event.target.value })}
              />
            )}
          </Field>
          <Field label={t("export.manual.caption")}>
            {(props) => (
              <Textarea {...props} rows={2} value={draft.caption} onChange={(event) => update(draft.id, { caption: event.target.value })} />
            )}
          </Field>
        </Card>
      ))}

      <div className="flex justify-between">
        <Button
          variant="outline"
          onClick={() => {
            setDrafts((current) => [...current, emptyDraft(nextId)]);
            setNextId(nextId + 1);
          }}
        >
          <Plus />
          {t("export.manual.addStep")}
        </Button>
        <Button onClick={() => setOpen(true)}>
          <Film />
          {t("export.title")}
        </Button>
      </div>

      {open && (
        <ExportDialog
          projectId="ekspor-manual"
          title={title.trim() || t("export.manual.defaultTitle")}
          steps={steps}
          onClose={() => setOpen(false)}
        />
      )}
    </div>
  );
}
