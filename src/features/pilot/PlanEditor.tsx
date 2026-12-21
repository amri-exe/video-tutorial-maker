import { ArrowDown, ArrowUp, Plus, Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";
import { Field } from "@/components/ui/field";
import { Input, Textarea } from "@/components/ui/input";

import { addStep, moveStep, removeStep, updateStep } from "./planEdit";
import type { Plan, PlanStep } from "./types";

type Props = { plan: Plan; onChange: (plan: Plan) => void; disabled?: boolean };

/** Daftar langkah yang bisa diedit sebelum dijalankan. */
export function PlanEditor({ plan, onChange, disabled = false }: Props) {
  const { t } = useTranslation();
  const set = (index: number, change: Partial<PlanStep>) => onChange(updateStep(plan, index, change));

  return (
    <div className="space-y-4">
      {plan.steps.length === 0 && <p className="text-sm text-muted-foreground">{t("pilot.plan.empty")}</p>}
      <ol className="space-y-4">
        {plan.steps.map((step, index) => (
          // Urutan bisa berubah, tapi langkah tidak punya id; indeks cukup karena semua isian terkendali.
          <li key={index} className="space-y-3 rounded-md border p-4">
            <div className="flex items-center justify-between gap-2">
              <p className="text-sm font-semibold">{t("pilot.plan.stepLabel", { number: index + 1 })}</p>
              <div className="flex gap-1">
                <Button
                  size="sm"
                  variant="ghost"
                  aria-label={t("pilot.plan.moveUp")}
                  disabled={disabled || index === 0}
                  onClick={() => onChange(moveStep(plan, index, -1))}
                >
                  <ArrowUp />
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  aria-label={t("pilot.plan.moveDown")}
                  disabled={disabled || index === plan.steps.length - 1}
                  onClick={() => onChange(moveStep(plan, index, 1))}
                >
                  <ArrowDown />
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  aria-label={t("pilot.plan.remove")}
                  disabled={disabled}
                  onClick={() => onChange(removeStep(plan, index))}
                >
                  <Trash2 />
                </Button>
              </div>
            </div>
            <Field label={t("pilot.plan.stepTitle")}>
              {(control) => (
                <Input
                  {...control}
                  disabled={disabled}
                  value={step.title}
                  onChange={(event) => set(index, { title: event.target.value })}
                />
              )}
            </Field>
            <Field
              label={t("pilot.plan.instruction")}
              hint={step.secret ? t("pilot.plan.secretHint") : undefined}
            >
              {(control) => (
                <Textarea
                  {...control}
                  rows={2}
                  disabled={disabled || step.secret}
                  value={step.instruction}
                  onChange={(event) => set(index, { instruction: event.target.value })}
                />
              )}
            </Field>
            <Field label={t("pilot.plan.narration")}>
              {(control) => (
                <Textarea
                  {...control}
                  rows={2}
                  disabled={disabled}
                  value={step.narration}
                  onChange={(event) => set(index, { narration: event.target.value })}
                />
              )}
            </Field>
            <Field label={t("pilot.plan.onScreenText")}>
              {(control) => (
                <Input
                  {...control}
                  disabled={disabled}
                  value={step.onScreenText}
                  onChange={(event) => set(index, { onScreenText: event.target.value })}
                />
              )}
            </Field>
            <label className="flex items-center gap-2 text-sm">
              <input
                type="checkbox"
                className="size-4 accent-primary"
                disabled={disabled}
                checked={step.secret}
                onChange={(event) => set(index, { secret: event.target.checked })}
              />
              {t("pilot.plan.secret")}
            </label>
          </li>
        ))}
      </ol>
      <Button variant="outline" disabled={disabled} onClick={() => onChange(addStep(plan))}>
        <Plus />
        {t("pilot.plan.add")}
      </Button>
    </div>
  );
}
