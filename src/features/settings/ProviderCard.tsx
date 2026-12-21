import { useState } from "react";
import { useTranslation } from "react-i18next";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardHeader } from "@/components/ui/card";
import { Field } from "@/components/ui/field";
import { Input, Textarea } from "@/components/ui/input";

import { backend } from "./backend";
import { useSettings } from "./SettingsContext";
import type { SecretId, Settings, VoiceProviderId } from "./types";
import { ActionStatus, FormError, useAction } from "./useAction";
import { parseNumber, type NumberRule } from "./validation";

export type ProviderField<K extends string> = {
  name: K;
  /** Kunci label di `fields.*`. */
  label: string;
  /** Aturan angka. Tanpa aturan berarti teks biasa. */
  rule?: NumberRule;
};

type Values<K extends string> = Record<K, string | number | null>;

type ProviderCardProps<K extends string> = {
  secretId: SecretId;
  title: string;
  description: string;
  badge?: string;
  fields: ProviderField<K>[];
  initial: Record<K, string>;
  /** Menaruh nilai form ke pengaturan. Angka kosong menjadi null. */
  apply: (settings: Settings, values: Values<K>) => Settings;
  /** Bila diisi, kartu menampilkan "Coba suara" untuk penyedia ini. */
  sampleProvider?: VoiceProviderId;
};

function playMp3(base64: string) {
  return new Audio(`data:audio/mpeg;base64,${base64}`).play();
}

export function ProviderCard<K extends string>(props: ProviderCardProps<K>) {
  const { secretId, title, description, badge, fields, initial, apply, sampleProvider } = props;
  const { t } = useTranslation();
  const { secrets, update, setSecret, deleteSecret } = useSettings();
  const { state, run, busy } = useAction();

  const [draft, setDraft] = useState(initial);
  const [apiKey, setApiKey] = useState("");
  const [invalid, setInvalid] = useState<ReadonlySet<K>>(new Set());
  const [sampleText, setSampleText] = useState(() => t("settings.voice.sampleDefault"));
  const hasKey = secrets[secretId];

  /** Menyimpan isian dan kunci. Aksi lain memanggil ini dulu supaya yang diuji adalah yang terlihat. */
  async function persist() {
    const values = {} as Values<K>;
    const bad = new Set<K>();
    for (const field of fields) {
      const text = draft[field.name].trim();
      if (!field.rule) {
        values[field.name] = text;
        continue;
      }
      const parsed = parseNumber(text, field.rule);
      if (parsed.ok) values[field.name] = parsed.value;
      else bad.add(field.name);
    }
    setInvalid(bad);
    if (bad.size > 0) throw new FormError(t("status.fixFields"));

    await update((current) => apply(current, values));
    if (apiKey.trim() !== "") {
      await setSecret(secretId, apiKey.trim());
      setApiKey("");
    }
  }

  const save = () =>
    run(async () => {
      await persist();
      return t("status.saved");
    });

  const test = () =>
    run(async () => {
      await persist();
      await backend.testConnection(secretId);
      return t("status.testOk");
    });

  const sample = (provider: VoiceProviderId) =>
    run(async () => {
      await persist();
      await playMp3(await backend.sampleVoice(provider, sampleText));
      return t("status.sampleOk");
    });

  const removeKey = () =>
    run(async () => {
      await deleteSecret(secretId);
      setApiKey("");
      return t("status.keyDeleted");
    });

  return (
    <Card>
      <CardHeader
        title={title}
        description={description}
        aside={
          <div className="flex shrink-0 gap-2">
            {badge && <Badge tone="primary">{badge}</Badge>}
            <Badge tone={hasKey ? "success" : "neutral"}>{t(hasKey ? "settings.key.saved" : "settings.key.empty")}</Badge>
          </div>
        }
      />

      <div className="grid gap-4 sm:grid-cols-2">
        <div className="sm:col-span-2">
          <Field label={t("fields.apiKey")} hint={t("settings.key.hint")}>
            {(control) => (
              <div className="flex gap-2">
                <Input
                  {...control}
                  type="password"
                  autoComplete="off"
                  spellCheck={false}
                  value={apiKey}
                  onChange={(event) => setApiKey(event.target.value)}
                  placeholder={t(hasKey ? "settings.key.placeholderSaved" : "settings.key.placeholderEmpty")}
                />
                {hasKey && (
                  <Button variant="destructive" onClick={removeKey} disabled={busy}>
                    {t("settings.key.delete")}
                  </Button>
                )}
              </div>
            )}
          </Field>
        </div>

        {fields.map((field) => (
          <Field
            key={field.name}
            label={t(`fields.${field.label}`)}
            hint={draft[field.name].trim() === "" ? t("validation.required") : undefined}
            error={invalid.has(field.name) && field.rule ? t(`validation.${field.rule}`) : undefined}
          >
            {(control) => (
              <Input
                {...control}
                inputMode={field.rule ? "decimal" : undefined}
                autoComplete="off"
                spellCheck={false}
                value={draft[field.name]}
                onChange={(event) => setDraft({ ...draft, [field.name]: event.target.value })}
              />
            )}
          </Field>
        ))}

        {sampleProvider && (
          <div className="sm:col-span-2">
            <Field label={t("settings.voice.sampleText")}>
              {(control) => (
                <Textarea
                  {...control}
                  rows={2}
                  maxLength={300}
                  value={sampleText}
                  onChange={(event) => setSampleText(event.target.value)}
                />
              )}
            </Field>
          </div>
        )}
      </div>

      <footer className="mt-5 flex flex-wrap items-center gap-2">
        <Button onClick={save} disabled={busy}>
          {t("actions.save")}
        </Button>
        <Button variant="outline" onClick={test} disabled={busy}>
          {t("actions.test")}
        </Button>
        {sampleProvider && (
          <Button variant="outline" onClick={() => sample(sampleProvider)} disabled={busy}>
            {t("actions.sample")}
          </Button>
        )}
        <div className="ml-2">
          <ActionStatus state={state} />
        </div>
      </footer>
    </Card>
  );
}
