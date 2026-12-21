import type { ComponentProps } from "react";

import { cn } from "@/lib/utils";

type BadgeProps = ComponentProps<"span"> & { tone?: "neutral" | "success" | "primary" };

const tones = {
  neutral: "border-border text-muted-foreground",
  success: "border-success/40 text-success",
  primary: "border-primary/50 text-primary",
};

export function Badge({ className, tone = "neutral", ...props }: BadgeProps) {
  return (
    <span
      className={cn("inline-flex items-center rounded-full border px-2 py-0.5 text-xs font-medium", tones[tone], className)}
      {...props}
    />
  );
}
