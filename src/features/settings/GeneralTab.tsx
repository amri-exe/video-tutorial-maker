import { useTranslation } from "react-i18next";

import { Card, CardHeader } from "@/components/ui/card";
import { Field } from "@/components/ui/field";
import { Select } from "@/components/ui/input";

import { useSettings } from "./SettingsContext";
import type { Language, RecorderFps, Theme } from "./types";
import { ActionStatus, useAction } from "./useAction";

export function GeneralTab() {
  const { t } = useTranslation();
  const { settings, update } = useSettings();
  const { state, run } = useAction();

  // Bahasa dan tema langsung disimpan saat dipilih.
  const change = (general: Partial<{ language: Language; theme: Theme }>) =>
    run(async () => {
      await update((current) => ({ ...current, general: { ...current.general, ...general } }));
      return t("status.saved");
    });

  const changeFps = (fps: RecorderFps) =>
    run(async () => {
      await update((current) => ({ ...current, recorder: { ...current.recorder, fps } }));
      return t("status.saved");
    });

  return (
    <div className="space-y-6">
    <Card>
      <CardHeader title={t("settings.general.title")} />
      <div className="grid gap-4 sm:grid-cols-2">
        <Field label={t("settings.general.language")}>
          {(control) => (
            <Select
              {...control}
              value={settings.general.language}
              onChange={(event) => change({ language: event.target.value as Language })}
            >
              <option value="id">Bahasa Indonesia</option>
              <option value="en">English</option>
            </Select>
          )}
        </Field>
        <Field label={t("settings.general.theme")}>
          {(control) => (
            <Select
              {...control}
              value={settings.general.theme}
              onChange={(event) => change({ theme: event.target.value as Theme })}
            >
              <option value="dark">{t("settings.general.themeDark")}</option>
              <option value="light">{t("settings.general.themeLight")}</option>
            </Select>
          )}
        </Field>
      </div>
    </Card>
    <Card>
      <CardHeader title={t("settings.recorder.title")} description={t("settings.recorder.description")} />
      <div className="grid gap-4 sm:grid-cols-2">
        <Field label={t("fields.fps")}>
          {(control) => (
            <Select
              {...control}
              value={settings.recorder.fps}
              onChange={(event) => changeFps(Number(event.target.value) as RecorderFps)}
            >
              <option value={30}>{t("settings.recorder.fps30")}</option>
              <option value={60}>{t("settings.recorder.fps60")}</option>
            </Select>
          )}
        </Field>
      </div>
    </Card>
    <ActionStatus state={state} />
    </div>
  );
}
