import { useTranslation } from "react-i18next";

import { Badge } from "@/components/ui/badge";
import { cn } from "@/lib/utils";

import type { StepStatus } from "./logic";

export type ShownStatus = StepStatus | "busy" | "failed";

const tones: Record<ShownStatus, string> = {
  empty: "border-border text-muted-foreground",
  none: "border-border text-muted-foreground",
  busy: "border-primary/50 text-primary",
  ready: "border-success/40 text-success",
  stale: "border-warning/50 text-warning",
  failed: "border-destructive/50 text-destructive",
};

export function StatusBadge({ status }: { status: ShownStatus }) {
  const { t } = useTranslation();
  return <Badge className={cn(tones[status])}>{t(`editor.status.${status}`)}</Badge>;
}
