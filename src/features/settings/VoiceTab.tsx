import { useTranslation } from "react-i18next";

import { Card, CardHeader } from "@/components/ui/card";
import { Field } from "@/components/ui/field";
import { Select } from "@/components/ui/input";

import { ProviderCard } from "./ProviderCard";
import { useSettings } from "./SettingsContext";
import type { VoiceProviderId } from "./types";
import { ActionStatus, useAction } from "./useAction";
import { numberToText } from "./validation";

export function VoiceTab() {
  const { t } = useTranslation();
  const { settings, update } = useSettings();
  const { state, run } = useAction();
  const { activeProvider, elevenlabs, azure } = settings.voice;
  const activeBadge = (id: VoiceProviderId) => (activeProvider === id ? t("settings.voice.active") : undefined);

  const changeActive = (id: VoiceProviderId) =>
    run(async () => {
      await update((current) => ({ ...current, voice: { ...current.voice, activeProvider: id } }));
      return t("status.saved");
    });

  return (
    <div className="space-y-5">
      <Card>
        <CardHeader title={t("settings.voice.activeTitle")} description={t("settings.voice.activeDescription")} />
        <div className="max-w-xs">
          <Field label={t("settings.pilot.provider")}>
            {(control) => (
              <Select
                {...control}
                value={activeProvider}
                onChange={(event) => changeActive(event.target.value as VoiceProviderId)}
              >
                <option value="elevenlabs">ElevenLabs</option>
                <option value="azure">Azure Speech</option>
              </Select>
            )}
          </Field>
        </div>
        <div className="mt-3">
          <ActionStatus state={state} />
        </div>
      </Card>

      <ProviderCard
        secretId="elevenlabs"
        sampleProvider="elevenlabs"
        title="ElevenLabs"
        description={t("settings.voice.elevenlabsDescription")}
        badge={activeBadge("elevenlabs")}
        fields={[
          { name: "voiceId", label: "voiceId" },
          { name: "modelId", label: "modelId" },
          { name: "stability", label: "stability", rule: "unit" },
          { name: "similarity", label: "similarity", rule: "unit" },
        ]}
        initial={{
          voiceId: elevenlabs.voiceId,
          modelId: elevenlabs.modelId,
          stability: numberToText(elevenlabs.stability),
          similarity: numberToText(elevenlabs.similarity),
        }}
        apply={(current, values) => ({
          ...current,
          voice: {
            ...current.voice,
            elevenlabs: {
              voiceId: values.voiceId as string,
              modelId: values.modelId as string,
              stability: values.stability as number | null,
              similarity: values.similarity as number | null,
            },
          },
        })}
      />

      <ProviderCard
        secretId="azure"
        sampleProvider="azure"
        title="Azure Speech"
        description={t("settings.voice.azureDescription")}
        badge={activeBadge("azure")}
        fields={[
          { name: "region", label: "region" },
          { name: "voiceName", label: "voiceName" },
        ]}
        initial={{ region: azure.region, voiceName: azure.voiceName }}
        apply={(current, values) => ({
          ...current,
          voice: {
            ...current.voice,
            azure: { region: values.region as string, voiceName: values.voiceName as string },
          },
        })}
      />
    </div>
  );
}
