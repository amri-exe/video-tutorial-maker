import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";

import i18n from "@/i18n";

import { backend } from "./backend";
import type { SecretId, SecretStatus, Settings } from "./types";

type SettingsContextValue = {
  settings: Settings;
  secrets: SecretStatus;
  /** Menyimpan perubahan di atas pengaturan terbaru, supaya kartu lain tidak tertimpa. */
  update: (change: (current: Settings) => Settings) => Promise<Settings>;
  setSecret: (id: SecretId, value: string) => Promise<void>;
  deleteSecret: (id: SecretId) => Promise<void>;
};

const SettingsContext = createContext<SettingsContextValue | null>(null);

type Loaded = { settings: Settings; secrets: SecretStatus };

export function SettingsProvider({ children }: { children: ReactNode }) {
  const { t } = useTranslation();
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let cancelled = false;
    Promise.all([backend.loadSettings(), backend.secretStatus()])
      .then(([settings, secrets]) => {
        if (cancelled) return;
        setLoaded({ settings, secrets });
      })
      .catch(() => !cancelled && setFailed(true));
    return () => {
      cancelled = true;
    };
  }, []);

  const language = loaded?.settings.general.language;
  const theme = loaded?.settings.general.theme;

  useEffect(() => {
    if (!language) return;
    void i18n.changeLanguage(language);
    document.documentElement.lang = language;
  }, [language]);

  useEffect(() => {
    if (theme) document.documentElement.classList.toggle("dark", theme === "dark");
  }, [theme]);

  const current = loaded?.settings;
  const update = useCallback<SettingsContextValue["update"]>(
    async (change) => {
      if (!current) throw new Error("settings not loaded");
      const saved = await backend.saveSettings(change(current));
      setLoaded((previous) => previous && { ...previous, settings: saved });
      return saved;
    },
    [current],
  );

  const refreshSecrets = useCallback(async () => {
    const secrets = await backend.secretStatus();
    setLoaded((current) => current && { ...current, secrets });
  }, []);

  const setSecret = useCallback<SettingsContextValue["setSecret"]>(
    async (id, value) => {
      await backend.setSecret(id, value);
      await refreshSecrets();
    },
    [refreshSecrets],
  );

  const deleteSecret = useCallback<SettingsContextValue["deleteSecret"]>(
    async (id) => {
      await backend.deleteSecret(id);
      await refreshSecrets();
    },
    [refreshSecrets],
  );

  const value = useMemo(
    () => loaded && { ...loaded, update, setSecret, deleteSecret },
    [loaded, update, setSecret, deleteSecret],
  );

  if (!value) {
    return (
      <div className="flex h-full items-center justify-center text-sm text-muted-foreground">
        {failed ? t("app.loadFailed") : t("app.loading")}
      </div>
    );
  }
  return <SettingsContext.Provider value={value}>{children}</SettingsContext.Provider>;
}

export function useSettings(): SettingsContextValue {
  const value = useContext(SettingsContext);
  if (!value) throw new Error("useSettings must be used inside SettingsProvider");
  return value;
}
