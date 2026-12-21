import { useState } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";
import { Card, CardHeader } from "@/components/ui/card";
import { Field } from "@/components/ui/field";
import { Input, Select } from "@/components/ui/input";

import { ProviderCard } from "./ProviderCard";
import { useSettings } from "./SettingsContext";
import type { MouseSpeed, PilotProviderId } from "./types";
import { ActionStatus, FormError, useAction } from "./useAction";
import { numberToText, parseNumber, type NumberRule } from "./validation";

// `required`: tidak boleh dikosongkan. `needed`: boleh disimpan kosong, tapi
// Mode Otomatis tidak jalan sebelum diisi. Sisanya opsional.
const numberFields = [
  { name: "typingCps", rule: "typingCps", required: true, needed: true },
  { name: "maxSteps", rule: "positiveInt", required: false, needed: true },
  { name: "tokenLimit", rule: "positiveInt", required: false, needed: true },
  { name: "costLimitUsd", rule: "positiveNumber", required: false, needed: false },
  { name: "priceInputUsdPerMtok", rule: "positiveNumber", required: false, needed: false },
  { name: "priceOutputUsdPerMtok", rule: "positiveNumber", required: false, needed: false },
] as const satisfies readonly { name: string; rule: NumberRule; required: boolean; needed: boolean }[];

type NumberFieldName = (typeof numberFields)[number]["name"];

export function PilotTab() {
  const { t } = useTranslation();
  const { settings, update } = useSettings();
  const provider = useAction();
  const behavior = useAction();
  const { pilot } = settings;

  const [mouseSpeed, setMouseSpeed] = useState(pilot.mouseSpeed);
  const [draft, setDraft] = useState<Record<NumberFieldName, string>>({
    typingCps: numberToText(pilot.typingCps),
    maxSteps: numberToText(pilot.maxSteps),
    tokenLimit: numberToText(pilot.tokenLimit),
    costLimitUsd: numberToText(pilot.costLimitUsd),
    priceInputUsdPerMtok: numberToText(pilot.priceInputUsdPerMtok),
    priceOutputUsdPerMtok: numberToText(pilot.priceOutputUsdPerMtok),
  });
  const [invalid, setInvalid] = useState<ReadonlySet<NumberFieldName>>(new Set());

  const chosenBadge = (id: PilotProviderId) => (pilot.provider === id ? t("settings.pilot.chosen") : undefined);

  const changeProvider = (value: string) =>
    provider.run(async () => {
      const next = value === "" ? null : (value as PilotProviderId);
      await update((current) => ({ ...current, pilot: { ...current.pilot, provider: next } }));
      return t("status.saved");
    });

  const saveBehavior = () =>
    behavior.run(async () => {
      const values = {} as Record<NumberFieldName, number | null>;
      const bad = new Set<NumberFieldName>();
      for (const field of numberFields) {
        const parsed = parseNumber(draft[field.name], field.rule);
        // Kecepatan ketik punya nilai awal, jadi tidak boleh dikosongkan.
        if (!parsed.ok || (field.required && parsed.value === null)) bad.add(field.name);
        else values[field.name] = parsed.value;
      }
      setInvalid(bad);
      if (bad.size > 0) throw new FormError(t("status.fixFields"));

      await update((current) => ({
        ...current,
        pilot: {
          ...current.pilot,
          mouseSpeed,
          typingCps: values.typingCps ?? current.pilot.typingCps,
          maxSteps: values.maxSteps,
          tokenLimit: values.tokenLimit,
          costLimitUsd: values.costLimitUsd,
          priceInputUsdPerMtok: values.priceInputUsdPerMtok,
          priceOutputUsdPerMtok: values.priceOutputUsdPerMtok,
        },
      }));
      return t("status.saved");
    });

  return (
    <div className="space-y-5">
      <Card>
        <CardHeader title={t("settings.pilot.providerTitle")} description={t("settings.pilot.providerDescription")} />
        <div className="max-w-xs">
          <Field
            label={t("settings.pilot.provider")}
            hint={pilot.provider === null ? t("validation.required") : undefined}
          >
            {(control) => (
              <Select {...control} value={pilot.provider ?? ""} onChange={(event) => changeProvider(event.target.value)}>
                <option value="">{t("settings.pilot.notChosen")}</option>
                <option value="claude">Claude API</option>
                <option value="openai">OpenAI API</option>
              </Select>
            )}
          </Field>
        </div>
        <div className="mt-3">
          <ActionStatus state={provider.state} />
        </div>
      </Card>

      <ProviderCard
        secretId="claude"
        title="Claude API"
        description="Anthropic"
        badge={chosenBadge("claude")}
        fields={[{ name: "modelId", label: "modelId" }]}
        initial={{ modelId: pilot.claudeModelId }}
        apply={(current, values) => ({
          ...current,
          pilot: { ...current.pilot, claudeModelId: values.modelId as string },
        })}
      />

      <ProviderCard
        secretId="openai"
        title="OpenAI API"
        description="OpenAI"
        badge={chosenBadge("openai")}
        fields={[{ name: "modelId", label: "modelId" }]}
        initial={{ modelId: pilot.openaiModelId }}
        apply={(current, values) => ({
          ...current,
          pilot: { ...current.pilot, openaiModelId: values.modelId as string },
        })}
      />

      <Card>
        <CardHeader title={t("settings.pilot.behaviorTitle")} description={t("settings.pilot.behaviorDescription")} />
        <div className="grid gap-4 sm:grid-cols-2">
          <Field label={t("settings.pilot.mouseSpeed")}>
            {(control) => (
              <Select {...control} value={mouseSpeed} onChange={(event) => setMouseSpeed(event.target.value as MouseSpeed)}>
                <option value="slow">{t("settings.pilot.mouseSlow")}</option>
                <option value="medium">{t("settings.pilot.mouseMedium")}</option>
                <option value="fast">{t("settings.pilot.mouseFast")}</option>
              </Select>
            )}
          </Field>
          {numberFields.map((field) => (
            <Field
              key={field.name}
              label={t(`fields.${field.name}`)}
              hint={
                draft[field.name].trim() !== ""
                  ? undefined
                  : field.needed
                    ? t("validation.required")
                    : t("validation.optional")
              }
              error={invalid.has(field.name) ? t(`validation.${field.rule}`) : undefined}
            >
              {(control) => (
                <Input
                  {...control}
                  inputMode="decimal"
                  autoComplete="off"
                  value={draft[field.name]}
                  onChange={(event) => setDraft({ ...draft, [field.name]: event.target.value })}
                />
              )}
            </Field>
          ))}
        </div>
        <footer className="mt-5 flex items-center gap-3">
          <Button onClick={saveBehavior} disabled={behavior.busy}>
            {t("actions.save")}
          </Button>
          <ActionStatus state={behavior.state} />
        </footer>
      </Card>
    </div>
  );
}
