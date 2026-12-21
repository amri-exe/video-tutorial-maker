import { TriangleAlert } from "lucide-react";
import { useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";

type Props = { provider: string; onConfirm: () => void; onCancel: () => void };

/** Peringatan wajib sebelum pilot jalan: seluruh layar dikirim ke layanan AI. */
export function RunWarningDialog({ provider, onConfirm, onCancel }: Props) {
  const { t } = useTranslation();
  const titleId = useId();
  const [acknowledged, setAcknowledged] = useState(false);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => event.key === "Escape" && onCancel();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onCancel]);

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-6">
      <div role="dialog" aria-modal="true" aria-labelledby={titleId} className="w-full max-w-lg rounded-lg border bg-card p-6">
        <h2 id={titleId} className="flex items-center gap-2 text-lg font-semibold">
          <TriangleAlert className="size-5 text-destructive" aria-hidden />
          {t("pilot.run.warningTitle")}
        </h2>
        <ul className="mt-4 list-disc space-y-2 pl-5 text-sm">
          <li>{t("pilot.run.warningScreen", { provider })}</li>
          <li>{t("pilot.run.warningClose")}</li>
          <li>{t("pilot.run.warningControl")}</li>
          <li>{t("pilot.run.warningStop")}</li>
          <li>{t("pilot.run.warningSecret")}</li>
        </ul>
        <label className="mt-5 flex items-start gap-2 text-sm font-medium">
          <input
            type="checkbox"
            className="mt-0.5 size-4 accent-primary"
            checked={acknowledged}
            onChange={(event) => setAcknowledged(event.target.checked)}
          />
          {t("pilot.run.warningAck")}
        </label>
        <footer className="mt-6 flex justify-end gap-3">
          <Button variant="outline" onClick={onCancel}>
            {t("pilot.run.cancel")}
          </Button>
          <Button disabled={!acknowledged} onClick={onConfirm}>
            {t("pilot.run.begin")}
          </Button>
        </footer>
      </div>
    </div>
  );
}
