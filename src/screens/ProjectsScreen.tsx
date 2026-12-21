import { Clapperboard, Plus } from "lucide-react";
import { useTranslation } from "react-i18next";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import type { ScreenProps } from "@/app/screens";

/** Keadaan kosong. Daftar proyek, perekam, dan editor diisi oleh bagian berikutnya. */
export function ProjectsScreen({ navigate }: ScreenProps) {
  const { t } = useTranslation();
  return (
    <div className="flex h-full flex-col p-8">
      <header className="flex items-center justify-between">
        <h1 className="text-2xl font-semibold">{t("projects.title")}</h1>
        <div className="flex items-center gap-3">
          <Badge>{t("projects.comingSoon")}</Badge>
          <Button disabled>
            <Plus />
            {t("projects.newProject")}
          </Button>
        </div>
      </header>
      <div className="flex flex-1 flex-col items-center justify-center gap-3 text-center">
        <Clapperboard className="size-12 text-muted-foreground" aria-hidden />
        <h2 className="text-lg font-medium">{t("projects.emptyTitle")}</h2>
        <p className="max-w-sm text-sm text-muted-foreground">{t("projects.emptyBody")}</p>
        <Button variant="outline" className="mt-2" onClick={() => navigate("settings")}>
          {t("projects.openSettings")}
        </Button>
      </div>
    </div>
  );
}
