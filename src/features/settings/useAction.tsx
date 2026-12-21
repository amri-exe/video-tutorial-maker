import type { TFunction } from "i18next";
import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";

import { cn } from "@/lib/utils";

import { isAppError } from "./types";

type ActionState = { kind: "idle" } | { kind: "busy" } | { kind: "ok" | "error"; message: string };

/** Galat isian di form: pesan sudah diterjemahkan, tidak perlu dipetakan lagi. */
export class FormError extends Error {}

/** Mengubah galat dari mesin Rust menjadi kalimat untuk pengguna. */
export function errorMessage(t: TFunction, error: unknown): string {
  if (error instanceof FormError) return error.message;
  if (!isAppError(error)) return t("errors.unknown");
  const field = error.detail ? t(`fields.${error.detail}`, { defaultValue: error.detail }) : "";
  // Galat dengan beberapa sebab punya kalimat per sebab, mis. `errors.pilot_plan_detail.empty`.
  const specific = error.detail ? t(`errors.${error.code}_detail.${error.detail}`, { defaultValue: "" }) : "";
  return specific || t(`errors.${error.code}`, { field, detail: error.detail, defaultValue: t("errors.unknown") });
}

/** Menjalankan satu aksi (simpan, uji, coba) dan menyimpan pesan hasilnya. */
export function useAction() {
  const { t } = useTranslation();
  const [state, setState] = useState<ActionState>({ kind: "idle" });

  const run = useCallback(
    async (action: () => Promise<string>) => {
      setState({ kind: "busy" });
      try {
        setState({ kind: "ok", message: await action() });
      } catch (error) {
        setState({ kind: "error", message: errorMessage(t, error) });
      }
    },
    [t],
  );

  return { state, run, busy: state.kind === "busy" };
}

export function ActionStatus({ state }: { state: ActionState }) {
  const { t } = useTranslation();
  if (state.kind === "idle") return null;
  const text = state.kind === "busy" ? t("status.busy") : state.message;
  return (
    <p
      role="status"
      className={cn(
        "text-sm",
        state.kind === "ok" && "text-success",
        state.kind === "error" && "text-destructive",
        state.kind === "busy" && "text-muted-foreground",
      )}
    >
      {text}
    </p>
  );
}
