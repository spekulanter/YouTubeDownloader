import type { ReactNode } from "react";

interface CheckRowProps {
  label: string;
  hint: ReactNode;
  checked: boolean;
  onChange: (on: boolean) => void;
  /** What can be done by hand, on the right. */
  children?: ReactNode;
}

/** One choice in the settings of the app. */
export function CheckRow({ label, hint, checked, onChange, children }: CheckRowProps) {
  return (
    <div className="panel-row">
      <label className="check">
        <input type="checkbox" checked={checked} onChange={(e) => onChange(e.target.checked)} />
        <span>{label}<small>{hint}</small></span>
      </label>
      {children && <div>{children}</div>}
    </div>
  );
}
