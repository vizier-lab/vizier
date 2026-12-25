import { useState } from "react";
import { MenuDivider } from "../Menu/Menu";
import { MenuItem } from "../MenuItem/MenuItem";
import { MoreMenu } from "../MoreMenu/MoreMenu";

export type SecretPickerProps = {
  /** The secrets that can be used here. */
  names: string[];
  onPick: (name: string) => void;
  /** Shows "Add secret" under the names. */
  onAdd?: () => void;
};

/** Past this many names the menu starts with a filter field. */
const FILTER_PAST = 8;

/** The key at the end of a field that takes a secret: choose a stored one instead of typing it. */
export function SecretPicker({ names, onPick, onAdd }: SecretPickerProps) {
  const [query, setQuery] = useState("");
  const shown = names.filter((name) => name.toLowerCase().includes(query.trim().toLowerCase()));
  const pick = (name: string) => {
    setQuery("");
    onPick(name);
  };
  return (
    <MoreMenu
      label="Use a secret"
      icon="key"
      size="sm"
      menuClassName="w-252"
      search={names.length > FILTER_PAST ? { value: query, onChange: setQuery, placeholder: "Search secrets" } : undefined}
    >
      <div className="flex max-h-240 flex-col overflow-y-auto">
        {shown.map((name) => (
          <MenuItem key={name} label={<span className="type-code">{name}</span>} onClick={() => pick(name)} />
        ))}
        {shown.length === 0 && <p className="px-8 py-6 type-small text-faint">{names.length === 0 ? "No secrets yet" : "No secret matches"}</p>}
      </div>
      {onAdd && (
        <>
          <MenuDivider />
          <MenuItem icon="plus" label="Add secret" onClick={onAdd} />
        </>
      )}
    </MoreMenu>
  );
}
