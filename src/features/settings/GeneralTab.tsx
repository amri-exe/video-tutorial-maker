import { useTranslation } from "react-i18next";

import { Card, CardHeader } from "@/components/ui/card";
import { Field } from "@/components/ui/field";
import { Select } from "@/components/ui/input";

import { useSettings } from "./SettingsContext";
import type { Language, Theme } from "./types";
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

  return (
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
      <div className="mt-4">
        <ActionStatus state={state} />
      </div>
    </Card>
  );
}
