import { Circle, RefreshCw, Square } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import type { ScreenProps } from "@/app/screens";
import { Button } from "@/components/ui/button";
import { Card, CardHeader } from "@/components/ui/card";
import { Field } from "@/components/ui/field";
import { Input, Select } from "@/components/ui/input";
import { areaToText, centeredArea, formatDuration, parseArea, type AreaText } from "@/features/recorder/area";
import { recorderBackend } from "@/features/recorder/backend";
import { isActive, type Area, type Sources } from "@/features/recorder/types";
import { useElapsed, useRecorderStatus } from "@/features/recorder/useRecorder";
import { useSettings } from "@/features/settings/SettingsContext";
import { isAppError, type AppError } from "@/features/settings/types";
import { ActionStatus, appErrorText, FormError, useAction } from "@/features/settings/useAction";

const COUNTDOWN_SECONDS = 3;
const AREA_FIELDS: (keyof Area)[] = ["x", "y", "width", "height"];
const NO_MICROPHONE = "";

type Mode = "full" | "area";
type Loaded = { kind: "loading" } | { kind: "ready"; sources: Sources } | { kind: "error"; error: AppError | null };

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

export function RecorderScreen({ navigate }: ScreenProps) {
  const { t } = useTranslation();
  const { settings, update } = useSettings();
  const status = useRecorderStatus();
  const elapsed = useElapsed(status.state === "recording" ? status.startedAtMs : null);
  const { state: action, run, busy } = useAction();

  const [loaded, setLoaded] = useState<Loaded>({ kind: "loading" });
  const [monitor, setMonitor] = useState(0);
  const [mode, setMode] = useState<Mode>("full");
  const [areaText, setAreaText] = useState<AreaText>({ x: "", y: "", width: "", height: "" });
  const [badFields, setBadFields] = useState<(keyof Area)[]>([]);
  const [microphone, setMicrophone] = useState(settings.recorder.microphone ?? NO_MICROPHONE);
  const [countdown, setCountdown] = useState<number | null>(null);
  const cancelled = useRef(false);

  const applySources = useCallback((sources: Sources) => {
    const first = sources.monitors.find((item) => item.primary) ?? sources.monitors[0];
    if (first) {
      setMonitor(first.index);
      setAreaText(areaToText(centeredArea(first, 1280, 720)));
    }
    // Mikrofon tersimpan yang sudah dicabut tidak dipilih lagi.
    setMicrophone((current) => (sources.microphones.some((item) => item.id === current) ? current : NO_MICROPHONE));
    setLoaded({ kind: "ready", sources });
  }, []);

  const load = useCallback(
    () =>
      recorderBackend
        .sources()
        .then(applySources)
        .catch((error: unknown) => setLoaded({ kind: "error", error: isAppError(error) ? error : null })),
    [applySources],
  );

  useEffect(() => {
    let active = true;
    recorderBackend
      .sources()
      .then((sources) => active && applySources(sources))
      .catch((error: unknown) => active && setLoaded({ kind: "error", error: isAppError(error) ? error : null }));
    return () => {
      active = false;
    };
  }, [applySources]);

  const sources = loaded.kind === "ready" ? loaded.sources : null;
  const selected = sources?.monitors.find((item) => item.index === monitor);
  const active = isActive(status.state);
  const counting = countdown !== null;

  const changeMonitor = (index: number) => {
    setMonitor(index);
    setBadFields([]);
    const next = sources?.monitors.find((item) => item.index === index);
    if (next) setAreaText(areaToText(centeredArea(next, 1280, 720)));
  };

  const start = () =>
    run(async () => {
      if (!selected) throw new FormError(t("recorder.noMonitor"));
      let area: Area | null = null;
      if (mode === "area") {
        const parsed = parseArea(areaText, selected);
        if (!parsed.ok) {
          setBadFields(parsed.fields);
          throw new FormError(t("status.fixFields"));
        }
        area = parsed.area;
        setAreaText(areaToText(area));
      }
      setBadFields([]);

      const chosen = microphone === NO_MICROPHONE ? null : microphone;
      if (chosen !== settings.recorder.microphone) {
        await update((current) => ({ ...current, recorder: { ...current.recorder, microphone: chosen } }));
      }

      cancelled.current = false;
      for (let left = COUNTDOWN_SECONDS; left > 0; left -= 1) {
        setCountdown(left);
        await sleep(1000);
        if (cancelled.current) {
          setCountdown(null);
          return t("recorder.cancelled");
        }
      }
      setCountdown(null);
      await recorderBackend.start({ monitor: selected.index, area, microphone: chosen, fps: settings.recorder.fps });
      return t("recorder.started");
    });

  const stop = () =>
    run(async () => {
      await recorderBackend.stop();
      return t("recorder.stopRequested");
    });

  const cancel = () => {
    cancelled.current = true;
  };

  return (
    <div className="mx-auto max-w-3xl space-y-6 p-8">
      <header>
        <h1 className="text-2xl font-semibold">{t("recorder.title")}</h1>
        <p className="mt-1 text-sm text-muted-foreground">{t("recorder.subtitle")}</p>
      </header>

      {loaded.kind === "loading" && <p className="text-sm text-muted-foreground">{t("recorder.loadingSources")}</p>}

      {loaded.kind === "error" && (
        <Card>
          <CardHeader title={t("recorder.sourcesFailed")} />
          <p className="text-sm text-destructive">
            {loaded.error ? appErrorText(t, loaded.error) : t("errors.unknown")}
          </p>
          <Button variant="outline" className="mt-4" onClick={() => void load()}>
            <RefreshCw />
            {t("recorder.reload")}
          </Button>
        </Card>
      )}

      {sources && (
        <Card>
          <CardHeader
            title={t("recorder.sourceTitle")}
            description={t("recorder.sourceDescription")}
            aside={
              <Button variant="ghost" size="sm" disabled={active || counting} onClick={() => void load()}>
                <RefreshCw />
                {t("recorder.reload")}
              </Button>
            }
          />
          <fieldset disabled={active || counting} className="grid gap-4 sm:grid-cols-2">
            <Field label={t("fields.monitor")}>
              {(control) => (
                <Select {...control} value={monitor} onChange={(event) => changeMonitor(Number(event.target.value))}>
                  {sources.monitors.map((item) => (
                    <option key={item.index} value={item.index}>
                      {t(item.primary ? "recorder.monitorPrimary" : "recorder.monitorOther", {
                        number: item.index + 1,
                        width: item.width,
                        height: item.height,
                      })}
                    </option>
                  ))}
                </Select>
              )}
            </Field>
            <Field label={t("recorder.mode")}>
              {(control) => (
                <Select {...control} value={mode} onChange={(event) => setMode(event.target.value as Mode)}>
                  <option value="full">{t("recorder.modeFull")}</option>
                  <option value="area">{t("recorder.modeArea")}</option>
                </Select>
              )}
            </Field>
            {mode === "area" && (
              <div className="grid grid-cols-2 gap-4 sm:col-span-2 sm:grid-cols-4">
                {AREA_FIELDS.map((key) => (
                  <Field
                    key={key}
                    label={t(`recorder.area.${key}`)}
                    error={badFields.includes(key) ? t("recorder.area.invalid") : undefined}
                  >
                    {(control) => (
                      <Input
                        {...control}
                        inputMode="numeric"
                        value={areaText[key]}
                        onChange={(event) => setAreaText((current) => ({ ...current, [key]: event.target.value }))}
                      />
                    )}
                  </Field>
                ))}
                <p className="col-span-2 text-xs text-muted-foreground sm:col-span-4">{t("recorder.area.hint")}</p>
              </div>
            )}
            <Field label={t("fields.microphone")} hint={t("recorder.microphoneHint")}>
              {(control) => (
                <Select {...control} value={microphone} onChange={(event) => setMicrophone(event.target.value)}>
                  <option value={NO_MICROPHONE}>{t("recorder.noMicrophone")}</option>
                  {sources.microphones.map((item) => (
                    <option key={item.id} value={item.id}>
                      {item.name}
                    </option>
                  ))}
                </Select>
              )}
            </Field>
            <Field
              label={t("fields.fps")}
              hint={
                <button type="button" className="underline" onClick={() => navigate("settings")}>
                  {t("recorder.changeInSettings")}
                </button>
              }
            >
              {(control) => <Input {...control} readOnly value={t("recorder.fpsValue", { fps: settings.recorder.fps })} />}
            </Field>
          </fieldset>
        </Card>
      )}

      {sources && (
        <Card>
          <div className="flex flex-wrap items-center gap-4">
            {!active && !counting && (
              <Button onClick={() => void start()} disabled={busy || !selected}>
                <Circle className="fill-current" />
                {t("recorder.start")}
              </Button>
            )}
            {counting && (
              <>
                <p className="text-3xl font-semibold tabular-nums" aria-live="assertive">
                  {countdown}
                </p>
                <p className="text-sm text-muted-foreground">{t("recorder.countdown")}</p>
                <Button variant="outline" onClick={cancel}>
                  {t("recorder.cancel")}
                </Button>
              </>
            )}
            {active && (
              <>
                <Button variant="destructive" onClick={() => void stop()} disabled={status.state === "stopping"}>
                  <Square className="fill-current" />
                  {t("recorder.stop")}
                </Button>
                <p className="text-2xl font-semibold tabular-nums" role="timer">
                  {formatDuration(elapsed)}
                </p>
                <p className="text-sm text-muted-foreground">{t(`recorder.state.${status.state}`)}</p>
              </>
            )}
          </div>
          {!active && !counting && status.state === "done" && status.path && (
            <div className="mt-4 space-y-1 text-sm">
              <p className="text-success">
                {t("recorder.done", { duration: formatDuration(status.durationMs ?? 0) })}
              </p>
              <p className="break-all font-mono text-xs text-muted-foreground">{status.path}</p>
            </div>
          )}
          {!active && !counting && status.state === "failed" && status.error && (
            <p className="mt-4 text-sm text-destructive">{appErrorText(t, status.error)}</p>
          )}
          {action.kind === "error" && (
            <div className="mt-4">
              <ActionStatus state={action} />
            </div>
          )}
        </Card>
      )}
    </div>
  );
}
