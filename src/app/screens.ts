import { Film, FolderOpen, Settings, type LucideIcon } from "lucide-react";
import type { ComponentType } from "react";

import { ExportScreen } from "@/screens/ExportScreen";
import { ProjectsScreen } from "@/screens/ProjectsScreen";
import { SettingsScreen } from "@/screens/SettingsScreen";

export type ScreenId = "projects" | "export" | "settings";

export type ScreenProps = { navigate: (id: ScreenId) => void };

export type Screen = {
  id: ScreenId;
  /** Kunci label di `nav.*`. */
  label: string;
  icon: LucideIcon;
  component: ComponentType<ScreenProps>;
};

// Layar baru (perekam, editor, Mode Otomatis) didaftarkan di sini.
export const screens: Screen[] = [
  { id: "projects", label: "projects", icon: FolderOpen, component: ProjectsScreen },
  { id: "export", label: "export", icon: Film, component: ExportScreen },
  { id: "settings", label: "settings", icon: Settings, component: SettingsScreen },
];
