import type { HTMLAttributes, ReactNode } from "react";
import { cx } from "../../lib/cx";
import { Checkbox } from "../Checkbox/Checkbox";

export type PermissionRowProps = {
  label: ReactNode;
  /** "agents:create". */
  permission: string;
  granted: boolean;
  onGrantedChange: (granted: boolean) => void;
  /** Built-in roles can't be edited. */
  disabled?: boolean;
} & Omit<HTMLAttributes<HTMLLabelElement>, "onChange">;

/** One permission in a role (X57): checkbox, what it allows, and its key. */
export function PermissionRow({ label, permission, granted, onGrantedChange, disabled, className, ...rest }: PermissionRowProps) {
  return (
    <label className={cx("flex items-start gap-12 py-6", disabled ? "[&>span:last-child]:opacity-40" : "cursor-pointer", className)} {...rest}>
      <Checkbox checked={granted} disabled={disabled} onChange={(e) => onGrantedChange(e.target.checked)} className="mt-2" />
      <span className="flex flex-col gap-2">
        <span className="type-ui text-fg">{label}</span>
        <span className="type-mono-xs text-faint">{permission}</span>
      </span>
    </label>
  );
}

export type PermissionGroupProps = {
  title: ReactNode;
  /** One short line beside the title: what the group is for. */
  description?: ReactNode;
  children: ReactNode;
} & HTMLAttributes<HTMLFieldSetElement>;

/** A heading over a group of PermissionRows. */
export function PermissionGroup({ title, description, children, className, ...rest }: PermissionGroupProps) {
  return (
    <fieldset className={cx("flex flex-col gap-2 border-0 p-0", className)} {...rest}>
      <legend className="flex w-full items-baseline justify-between gap-12 pb-6">
        <span className="type-ui-strong text-fg">{title}</span>
        {description && <span className="type-small text-muted">{description}</span>}
      </legend>
      {children}
    </fieldset>
  );
}
