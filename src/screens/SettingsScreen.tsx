import { useState } from "react";
import { useTranslation } from "react-i18next";

import { Tabs } from "@/components/ui/tabs";
import { GeneralTab } from "@/features/settings/GeneralTab";
import { PilotTab } from "@/features/settings/PilotTab";
import { VoiceTab } from "@/features/settings/VoiceTab";

type TabId = "general" | "voice" | "pilot";

export function SettingsScreen() {
  const { t } = useTranslation();
  const [tab, setTab] = useState<TabId>("voice");

  return (
    <div className="mx-auto max-w-3xl space-y-6 p-8">
      <header>
        <h1 className="text-2xl font-semibold">{t("settings.title")}</h1>
        <p className="mt-1 text-sm text-muted-foreground">{t("settings.subtitle")}</p>
      </header>
      <Tabs
        value={tab}
        onChange={setTab}
        tabs={[
          { id: "general", label: t("settings.tabs.general") },
          { id: "voice", label: t("settings.tabs.voice") },
          { id: "pilot", label: t("settings.tabs.pilot") },
        ]}
      />
      {tab === "general" && <GeneralTab />}
      {tab === "voice" && <VoiceTab />}
      {tab === "pilot" && <PilotTab />}
    </div>
  );
}
