import type { TFunction } from "i18next";
import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";

import { cn } from "@/lib/utils";

import { isAppError, type AppError } from "./types";

type ActionState = { kind: "idle" } | { kind: "busy" } | { kind: "ok" | "error"; message: string };

/** Galat isian di form: pesan sudah diterjemahkan, tidak perlu dipetakan lagi. */
export class FormError extends Error {}

/** Pesan galat mesin Rust dalam bahasa yang sedang dipakai. */
export function appErrorText(t: TFunction, error: AppError): string {
  const field = error.detail ? t(`fields.${error.detail}`, { defaultValue: error.detail }) : "";
  return t(`errors.${error.code}`, { field, detail: error.detail ?? "", defaultValue: t("errors.unknown") });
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
        let message = t("errors.unknown");
        if (error instanceof FormError) {
          message = error.message;
        } else if (isAppError(error)) {
          message = appErrorText(t, error);
        }
        setState({ kind: "error", message });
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
