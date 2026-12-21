import { useState } from "react";
import { useTranslation } from "react-i18next";

import { SettingsProvider } from "@/features/settings/SettingsContext";
import { cn } from "@/lib/utils";

import { screens, type ScreenId } from "./screens";

export function App() {
  const { t } = useTranslation();
  const [active, setActive] = useState<ScreenId>("projects");
  const ActiveScreen = screens.find((screen) => screen.id === active)?.component;

  return (
    <SettingsProvider>
      <div className="flex h-full">
        <aside className="flex w-60 shrink-0 flex-col border-r bg-sidebar">
          <div className="px-5 py-5">
            <p className="text-sm font-semibold leading-tight">{t("app.name")}</p>
          </div>
          <nav className="flex flex-col gap-1 px-3">
            {screens.map(({ id, label, icon: Icon }) => (
              <button
                key={id}
                type="button"
                aria-current={id === active ? "page" : undefined}
                onClick={() => setActive(id)}
                className={cn(
                  "flex items-center gap-3 rounded-md px-3 py-2 text-sm font-medium outline-none transition-colors focus-visible:ring-2 focus-visible:ring-ring",
                  id === active ? "bg-primary/15 text-foreground" : "text-muted-foreground hover:bg-muted hover:text-foreground",
                )}
              >
                <Icon className="size-4" aria-hidden />
                {t(`nav.${label}`)}
              </button>
            ))}
          </nav>
        </aside>
        <main className="min-w-0 flex-1 overflow-y-auto">{ActiveScreen && <ActiveScreen navigate={setActive} />}</main>
      </div>
    </SettingsProvider>
  );
}
