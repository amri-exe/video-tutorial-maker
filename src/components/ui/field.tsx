import { useId, type ReactElement, type ReactNode } from "react";

type FieldProps = {
  label: string;
  hint?: ReactNode;
  error?: ReactNode;
  /** Menerima id untuk dipasang ke kontrol, supaya label terhubung. */
  children: (props: { id: string; "aria-invalid": boolean }) => ReactElement;
};

export function Field({ label, hint, error, children }: FieldProps) {
  const id = useId();
  return (
    <div className="space-y-1.5">
      <label htmlFor={id} className="text-sm font-medium">
        {label}
      </label>
      {children({ id, "aria-invalid": Boolean(error) })}
      {error ? (
        <p className="text-xs text-destructive">{error}</p>
      ) : (
        hint && <p className="text-xs text-muted-foreground">{hint}</p>
      )}
    </div>
  );
}
