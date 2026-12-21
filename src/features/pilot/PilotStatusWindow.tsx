import { useTranslation } from "react-i18next";

import { RunPanel } from "./RunPanel";
import { usePilotStatus } from "./usePilotStatus";

/** Isi jendela kecil yang tampil saat pilot jalan. Tidak ikut terekam. */
export function PilotStatusWindow() {
  const { t } = useTranslation();
  const status = usePilotStatus();
  return (
    <div className="flex h-full flex-col justify-center gap-2 border bg-card px-4 py-3">
      <p className="text-xs font-semibold uppercase tracking-wide text-muted-foreground">{t("pilot.status.title")}</p>
      {status ? <RunPanel status={status} compact /> : <p className="text-sm">{t("pilot.status.starting")}</p>}
    </div>
  );
}
