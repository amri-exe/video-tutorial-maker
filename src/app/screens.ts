import { FolderOpen, Settings, Video, type LucideIcon } from "lucide-react";
import type { ComponentType } from "react";

import { ProjectsScreen } from "@/screens/ProjectsScreen";
import { RecorderScreen } from "@/screens/RecorderScreen";
import { SettingsScreen } from "@/screens/SettingsScreen";

export type ScreenId = "projects" | "recorder" | "settings";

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
  { id: "recorder", label: "recorder", icon: Video, component: RecorderScreen },
  { id: "settings", label: "settings", icon: Settings, component: SettingsScreen },
];
