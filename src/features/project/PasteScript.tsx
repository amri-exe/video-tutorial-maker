import { useState } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";
import { Card, CardHeader } from "@/components/ui/card";
import { Field } from "@/components/ui/field";
import { Textarea } from "@/components/ui/input";

import { paragraphCount } from "./logic";

type PasteScriptProps = {
  onPaste: (text: string) => void;
  onCancel: () => void;
};

/** "Tempel naskah": tiap paragraf (dipisah baris kosong) jadi satu langkah. */
export function PasteScript({ onPaste, onCancel }: PasteScriptProps) {
  const { t } = useTranslation();
  const [text, setText] = useState("");
  const count = paragraphCount(text);

  return (
    <Card className="flex flex-col gap-4">
      <CardHeader title={t("editor.pasteTitle")} description={t("editor.pasteDescription")} />
      <Field label={t("fields.script")} hint={t("editor.pasteCount", { n: count })}>
        {(field) => (
          <Textarea
            {...field}
            rows={12}
            autoFocus
            value={text}
            placeholder={t("editor.pastePlaceholder")}
            onChange={(event) => setText(event.target.value)}
          />
        )}
      </Field>
      <div className="flex gap-2">
        <Button onClick={() => onPaste(text)} disabled={count === 0}>
          {t("editor.pasteConfirm", { n: count })}
        </Button>
        <Button variant="ghost" onClick={onCancel}>
          {t("editor.cancel")}
        </Button>
      </div>
    </Card>
  );
}
