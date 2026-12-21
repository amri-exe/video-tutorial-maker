import { Play, Sparkles } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import type { ScreenProps } from "@/app/screens";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardHeader } from "@/components/ui/card";
import { Field } from "@/components/ui/field";
import { Textarea } from "@/components/ui/input";
import { Tabs } from "@/components/ui/tabs";
import { pilotBackend } from "@/features/pilot/backend";
import { PlanEditor } from "@/features/pilot/PlanEditor";
import { planFromLines, planProblem, splitLines } from "@/features/pilot/planEdit";
import { RunPanel } from "@/features/pilot/RunPanel";
import { RunWarningDialog } from "@/features/pilot/RunWarningDialog";
import { isRunning, type Plan, type PlanInput, type RunReport } from "@/features/pilot/types";
import { usePilotStatus } from "@/features/pilot/usePilotStatus";
import { useSettings } from "@/features/settings/SettingsContext";
import { ActionStatus, FormError, useAction } from "@/features/settings/useAction";

type Mode = PlanInput["mode"];

const providerNames = { claude: "Claude API (Anthropic)", openai: "OpenAI API" } as const;

/** Mode Otomatis: masukan → rencana AI → persetujuan → pilot jalan. */
export function PilotScreen({ navigate }: ScreenProps) {
  const { t } = useTranslation();
  const { settings, secrets } = useSettings();
  const { pilot } = settings;
  const status = usePilotStatus();
  const running = isRunning(status);

  const [mode, setMode] = useState<Mode>("topic");
  const [topic, setTopic] = useState("");
  const [lines, setLines] = useState("");
  const [plan, setPlan] = useState<Plan>({ steps: [] });
  const [confirming, setConfirming] = useState(false);
  const [report, setReport] = useState<RunReport | null>(null);
  const planning = useAction();
  const starting = useAction();

  // Laporan diambil setiap kali sesi berakhir.
  const ended = status !== null && !running;
  useEffect(() => {
    if (!ended) return;
    let cancelled = false;
    void pilotBackend
      .report()
      .then((next) => !cancelled && setReport(next))
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [ended, status?.state.kind]);

  const model = pilot.provider === "openai" ? pilot.openaiModelId : pilot.claudeModelId;
  const missing = [
    pilot.provider === null && "provider",
    pilot.provider !== null && !secrets[pilot.provider] && "key",
    pilot.provider !== null && model.trim() === "" && "model",
    pilot.maxSteps === null && "maxSteps",
    pilot.tokenLimit === null && "tokenLimit",
  ].filter((item): item is string => typeof item === "string");
  const ready = missing.length === 0;
  const problem = planProblem(plan, pilot.maxSteps);

  const input = (): PlanInput => {
    if (mode === "topic") {
      if (topic.trim() === "") throw new FormError(t("pilot.input.needTopic"));
      return { mode, topic };
    }
    const steps = splitLines(lines);
    if (steps.length === 0) throw new FormError(t("pilot.input.needSteps"));
    return { mode, steps };
  };

  const makePlan = () =>
    planning.run(async () => {
      const reply = await pilotBackend.makePlan(input());
      setPlan(reply.plan);
      const tokens = reply.usage.inputTokens + reply.usage.outputTokens;
      return t("pilot.input.planReady", { tokens: tokens.toLocaleString() });
    });

  const useAsIs = () =>
    planning.run(async () => {
      const made = input();
      if (made.mode !== "steps") throw new FormError(t("pilot.input.needSteps"));
      setPlan(planFromLines(made.steps));
      return t("pilot.input.planLocal");
    });

  const start = () => {
    setConfirming(false);
    setReport(null);
    void starting.run(async () => {
      await pilotBackend.run(plan);
      return t("pilot.run.started");
    });
  };

  return (
    <div className="mx-auto max-w-3xl space-y-6 p-8">
      <header>
        <h1 className="text-2xl font-semibold">{t("pilot.title")}</h1>
        <p className="mt-1 text-sm text-muted-foreground">{t("pilot.subtitle")}</p>
      </header>

      {!ready && (
        <Card>
          <CardHeader title={t("pilot.notReady.title")} description={t("pilot.notReady.description")} />
          <ul className="list-disc space-y-1 pl-5 text-sm">
            {missing.map((item) => (
              <li key={item}>{t(`pilot.notReady.${item}`)}</li>
            ))}
          </ul>
          <Button variant="outline" className="mt-4" onClick={() => navigate("settings")}>
            {t("projects.openSettings")}
          </Button>
        </Card>
      )}

      {status && (
        <Card>
          <CardHeader title={t("pilot.status.title")} />
          <RunPanel status={status} />
          {report && !running && (
            <div className="mt-4 border-t pt-4">
              <p className="text-sm font-medium">{t("pilot.report.title")}</p>
              <ul className="mt-2 space-y-1 text-sm">
                {report.steps.map((step) => (
                  <li key={step.number} className="flex items-center gap-2">
                    <Badge tone={step.status === "done" ? "success" : "neutral"}>{t(`pilot.report.${step.status}`)}</Badge>
                    <span className="truncate">
                      {step.number}. {step.title}
                    </span>
                  </li>
                ))}
              </ul>
              <p className="mt-2 text-xs text-muted-foreground">{t("pilot.report.recorder")}</p>
            </div>
          )}
        </Card>
      )}

      <Card>
        <CardHeader title={t("pilot.input.title")} description={t("pilot.input.description")} />
        <Tabs
          value={mode}
          onChange={setMode}
          tabs={[
            { id: "topic", label: t("pilot.input.modeTopic") },
            { id: "steps", label: t("pilot.input.modeSteps") },
          ]}
        />
        <div className="mt-4">
          {mode === "topic" ? (
            <Field label={t("pilot.input.topicLabel")}>
              {(control) => (
                <Textarea
                  {...control}
                  spellCheck={false}
                  rows={2}
                  maxLength={500}
                  placeholder={t("pilot.input.topicPlaceholder")}
                  value={topic}
                  onChange={(event) => setTopic(event.target.value)}
                />
              )}
            </Field>
          ) : (
            <Field label={t("pilot.input.stepsLabel")} hint={t("pilot.input.stepsHint")}>
              {(control) => (
                <Textarea
                  {...control}
                  spellCheck={false}
                  rows={6}
                  placeholder={t("pilot.input.stepsPlaceholder")}
                  value={lines}
                  onChange={(event) => setLines(event.target.value)}
                />
              )}
            </Field>
          )}
        </div>
        <footer className="mt-4 flex flex-wrap items-center gap-3">
          <Button onClick={makePlan} disabled={!ready || planning.busy || running}>
            <Sparkles />
            {t("pilot.input.makePlan")}
          </Button>
          {mode === "steps" && (
            <Button variant="outline" onClick={useAsIs} disabled={planning.busy || running}>
              {t("pilot.input.useAsIs")}
            </Button>
          )}
          <ActionStatus state={planning.state} />
        </footer>
      </Card>

      <Card>
        <CardHeader
          title={t("pilot.plan.title")}
          description={t("pilot.plan.description")}
          aside={
            <Badge>
              {pilot.maxSteps === null
                ? t("pilot.plan.count", { total: plan.steps.length })
                : t("pilot.plan.countMax", { total: plan.steps.length, max: pilot.maxSteps })}
            </Badge>
          }
        />
        <PlanEditor plan={plan} onChange={setPlan} disabled={running} />
        <footer className="mt-5 flex flex-wrap items-center gap-3 border-t pt-4">
          <Button onClick={() => setConfirming(true)} disabled={!ready || running || starting.busy || problem !== null}>
            <Play />
            {t("pilot.run.start")}
          </Button>
          {problem !== null && plan.steps.length > 0 && (
            <p className="text-sm text-destructive">{t(`pilot.plan.problem.${problem}`)}</p>
          )}
          {(running || starting.state.kind !== "ok") && <ActionStatus state={starting.state} />}
        </footer>
      </Card>

      {confirming && pilot.provider && (
        <RunWarningDialog
          provider={providerNames[pilot.provider]}
          onConfirm={start}
          onCancel={() => setConfirming(false)}
        />
      )}
    </div>
  );
}
