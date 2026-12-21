import { useTranslation } from "react-i18next";

import { cn } from "@/lib/utils";

import { formatDuration, stepStatus } from "./logic";
import { StatusBadge, type ShownStatus } from "./StatusBadge";
import type { Step } from "./types";

type StepListProps = {
  steps: Step[];
  selectedId: number | null;
  busyId: number | null;
  failedId: number | null;
  onSelect: (id: number) => void;
};

export function shownStatus(step: Step, busyId: number | null, failedId: number | null): ShownStatus {
  if (step.id === busyId) return "busy";
  if (step.id === failedId) return "failed";
  return stepStatus(step);
}

export function StepList({ steps, selectedId, busyId, failedId, onSelect }: StepListProps) {
  const { t } = useTranslation();
  return (
    <ol className="flex flex-col gap-1.5">
      {steps.map((step, index) => (
        <li key={step.id}>
          <button
            type="button"
            aria-current={step.id === selectedId ? "true" : undefined}
            onClick={() => onSelect(step.id)}
            className={cn(
              "w-full rounded-md border px-3 py-2.5 text-left outline-none transition-colors focus-visible:ring-2 focus-visible:ring-ring",
              step.id === selectedId ? "border-primary/60 bg-primary/10" : "bg-card hover:bg-muted",
            )}
          >
            <span className="flex items-center justify-between gap-2">
              <span className="text-sm font-medium">{t("editor.step", { number: index + 1 })}</span>
              <span className="flex items-center gap-2">
                {step.narration && (
                  <span className="text-xs tabular-nums text-muted-foreground">
                    {formatDuration(step.narration.durationMs)}
                  </span>
                )}
                <StatusBadge status={shownStatus(step, busyId, failedId)} />
              </span>
            </span>
            <span className="mt-1 block truncate text-xs text-muted-foreground">
              {step.screenText || step.script.trim() || t("editor.noScriptYet")}
            </span>
          </button>
        </li>
      ))}
    </ol>
  );
}
