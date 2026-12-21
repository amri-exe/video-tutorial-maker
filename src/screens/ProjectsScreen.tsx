import { Clapperboard, Plus } from "lucide-react";
import { useEffect, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import type { ScreenProps } from "@/app/screens";
import { projectBackend } from "@/features/project/backend";
import { ProjectEditor } from "@/features/project/ProjectEditor";
import type { ProjectSummary } from "@/features/project/types";
import { ActionStatus, useAction } from "@/features/settings/useAction";

/** Daftar proyek. Membuka satu proyek menampilkan editornya di layar yang sama. */
export function ProjectsScreen({ navigate }: ScreenProps) {
  const { t, i18n } = useTranslation();
  const { state, run, busy } = useAction();
  const [projects, setProjects] = useState<ProjectSummary[] | null>(null);
  const [open, setOpen] = useState<ProjectSummary | null>(null);
  const [name, setName] = useState("");

  useEffect(() => {
    if (open) return;
    let alive = true;
    projectBackend
      .listProjects()
      .then((list) => alive && setProjects(list))
      .catch(() => alive && setProjects([]));
    return () => {
      alive = false;
    };
  }, [open]);

  if (open) return <ProjectEditor key={open.id} project={open} onBack={() => setOpen(null)} />;

  const create = (event: FormEvent) => {
    event.preventDefault();
    void run(async () => {
      const project = await projectBackend.createProject(name);
      setName("");
      setOpen(project);
      return "";
    });
  };

  return (
    <div className="flex h-full flex-col gap-6 p-8">
      <header className="flex flex-wrap items-start justify-between gap-4">
        <h1 className="text-2xl font-semibold">{t("projects.title")}</h1>
        <form onSubmit={create} className="flex flex-col items-end gap-2">
          <div className="flex gap-2">
            <Input
              className="w-64"
              value={name}
              maxLength={100}
              aria-label={t("fields.projectName")}
              placeholder={t("projects.namePlaceholder")}
              onChange={(event) => setName(event.target.value)}
            />
            <Button type="submit" disabled={busy || name.trim() === ""}>
              <Plus />
              {t("projects.newProject")}
            </Button>
          </div>
          {state.kind === "error" && <ActionStatus state={state} />}
        </form>
      </header>

      {projects === null ? (
        <p className="text-sm text-muted-foreground">{t("app.loading")}</p>
      ) : projects.length === 0 ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-3 text-center">
          <Clapperboard className="size-12 text-muted-foreground" aria-hidden />
          <h2 className="text-lg font-medium">{t("projects.emptyTitle")}</h2>
          <p className="max-w-sm text-sm text-muted-foreground">{t("projects.emptyBody")}</p>
          <Button variant="outline" className="mt-2" onClick={() => navigate("settings")}>
            {t("projects.openSettings")}
          </Button>
        </div>
      ) : (
        <ul className="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
          {projects.map((project) => (
            <li key={project.id}>
              <button
                type="button"
                onClick={() => setOpen(project)}
                className="w-full rounded-lg border bg-card p-4 text-left outline-none transition-colors hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring"
              >
                <span className="block truncate text-base font-medium">{project.name}</span>
                <span className="mt-1 block text-sm text-muted-foreground">
                  {t("projects.steps", { n: project.stepCount })} ·{" "}
                  {new Date(project.createdAt).toLocaleDateString(i18n.language)}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
