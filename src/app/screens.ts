import { Bot, FolderOpen, Settings, type LucideIcon } from "lucide-react";
import type { ComponentType } from "react";

import { PilotScreen } from "@/screens/PilotScreen";
import { ProjectsScreen } from "@/screens/ProjectsScreen";
import { SettingsScreen } from "@/screens/SettingsScreen";

export type ScreenId = "projects" | "pilot" | "settings";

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
  { id: "pilot", label: "pilot", icon: Bot, component: PilotScreen },
  { id: "settings", label: "settings", icon: Settings, component: SettingsScreen },
];
