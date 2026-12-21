import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";
import { errorMessage } from "@/features/settings/useAction";
import { cn } from "@/lib/utils";

import { pilotBackend } from "./backend";
import { isRunning, type Decision, type PilotStatus, type RunState } from "./types";

function useStateText(state: RunState): string {
  const { t } = useTranslation();
  switch (state.kind) {
    case "countdown":
      return t("pilot.state.countdown", { seconds: state.seconds });
    case "waitingRisky":
      return t("pilot.state.waitingRisky", { reason: state.reason || t("pilot.failReason.unknown") });
    case "waitingFailed": {
      const reason = state.error
        ? errorMessage(t, state.error)
        : t(`pilot.failReason.${state.reason}`, { defaultValue: state.reason || t("pilot.failReason.unknown") });
      return t("pilot.state.waitingFailed", { reason });
    }
    case "failed":
      return t("pilot.state.failed", { reason: errorMessage(t, state.error) });
    default:
      return t(`pilot.state.${state.kind}`);
  }
}

const tones: Partial<Record<RunState["kind"], string>> = {
  waitingSecret: "text-primary",
  waitingRisky: "text-primary",
  waitingFailed: "text-destructive",
  failed: "text-destructive",
  finished: "text-success",
};

/** Keadaan pilot dan tombol keputusan. Dipakai di layar utama dan di bilah status. */
export function RunPanel({ status, compact = false }: { status: PilotStatus; compact?: boolean }) {
  const { t } = useTranslation();
  const text = useStateText(status.state);
  const decide = (decision: Decision) => void pilotBackend.decide(decision).catch(() => undefined);
  const kind = status.state.kind;

  return (
    <div className={cn("space-y-3", compact && "space-y-2")}>
      <div>
        {status.stepNumber > 0 && (
          <p className="truncate text-xs text-muted-foreground">
            {t("pilot.status.step", { number: status.stepNumber, total: status.stepTotal })}
            {status.stepTitle && ` · ${status.stepTitle}`}
          </p>
        )}
        <p role="status" className={cn("text-sm font-medium", tones[kind])}>
          {text}
        </p>
        <p className="text-xs text-muted-foreground">
          {t("pilot.status.actions", { total: status.actions })}
          {" · "}
          {t("pilot.status.tokens", {
            used: status.tokensUsed.toLocaleString(),
            limit: status.tokenLimit.toLocaleString(),
          })}
          {status.costUsd !== null && ` · ${t("pilot.status.cost", { cost: status.costUsd.toFixed(2) })}`}
        </p>
      </div>
      {isRunning(status) && (
        <div className="flex flex-wrap gap-2">
          {kind === "waitingSecret" && (
            <Button size="sm" onClick={() => decide("continue")}>
              {t("pilot.decision.continue")}
            </Button>
          )}
          {kind === "waitingRisky" && (
            <Button size="sm" onClick={() => decide("continue")}>
              {t("pilot.decision.allow")}
            </Button>
          )}
          {kind === "waitingFailed" && (
            <Button size="sm" onClick={() => decide("retry")}>
              {t("pilot.decision.retry")}
            </Button>
          )}
          {kind.startsWith("waiting") && (
            <Button size="sm" variant="outline" onClick={() => decide("skip")}>
              {t("pilot.decision.skip")}
            </Button>
          )}
          <Button size="sm" variant="destructive" onClick={() => void pilotBackend.stop().catch(() => undefined)}>
            {t("pilot.decision.stop")}
          </Button>
        </div>
      )}
    </div>
  );
}
