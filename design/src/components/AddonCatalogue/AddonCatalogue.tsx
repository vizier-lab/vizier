import { useState } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { Button } from "../Button/Button";
import { Dialog } from "../Dialog/Dialog";
import { IconButton } from "../IconButton/IconButton";
import { IntegrationLogo } from "../IntegrationLogo/IntegrationLogo";
import { SearchField } from "../SearchField/SearchField";

export type AddonEntry = {
  /** The addon kind id, which also picks its logo. */
  kind: string;
  name: string;
  /** What it adds, in one sentence. */
  description: string;
};

export type AddedAddonListProps = {
  addons: AddonEntry[];
  /** Opens its settings. */
  onOpen: (kind: string) => void;
  onRemove: (kind: string) => void;
  /** Opens the catalogue. */
  onAdd: () => void;
  className?: string;
};

/**
 * Only the addons already chosen, each opening its settings, and a button to the catalogue.
 * The list stays short however many addons exist.
 */
export function AddedAddonList({ addons, onOpen, onRemove, onAdd, className }: AddedAddonListProps) {
  return (
    <div className={cx("flex flex-col gap-10", className)}>
      {addons.length > 0 && (
        <ul aria-label="Added addons" className="-mx-8 flex flex-col">
          {addons.map((a) => (
            <li key={a.kind} className="flex items-center gap-4 rounded-md hover:bg-surface">
              <button
                type="button"
                aria-label={`${a.name}: settings`}
                onClick={() => onOpen(a.kind)}
                className="flex min-h-48 min-w-0 flex-1 items-center gap-12 rounded-md px-8 py-6 text-left focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-live"
              >
                <IntegrationLogo kind={a.kind} size={30} aria-hidden />
                <span className="flex min-w-0 flex-1 flex-col gap-2">
                  <span className="type-ui-medium text-fg">{a.name}</span>
                  <span className="truncate type-small text-muted">{a.description}</span>
                </span>
                <Icon name="chevron-right" size={15} tone="faint" />
              </button>
              <IconButton variant="ghost" size="sm" icon="close" aria-label={`Remove ${a.name}`} onClick={() => onRemove(a.kind)} />
            </li>
          ))}
        </ul>
      )}
      <Button icon="plus" className="w-max" onClick={onAdd}>
        Add addon
      </Button>
    </div>
  );
}

export type CatalogueEntry = AddonEntry & {
  /** Already chosen; or it has settings to fill in before it is added. */
  state: "added" | "setup" | "add";
};

export type AddonCatalogueProps = {
  open: boolean;
  onClose: () => void;
  addons: CatalogueEntry[];
  /** Adds it at once, or opens its settings when its state is "setup". */
  onPick: (kind: string) => void;
};

/** Every addon this person may add, searchable, each added in place or opened to set it up. */
export function AddonCatalogue({ open, onClose, addons, onPick }: AddonCatalogueProps) {
  const [query, setQuery] = useState("");
  const q = query.trim().toLowerCase();
  const hits = addons.filter((a) => `${a.name} ${a.description}`.toLowerCase().includes(q));
  return (
    <Dialog open={open} title="Add addons" confirmLabel="Done" cancelLabel="Close" onConfirm={onClose} onCancel={onClose}>
      <SearchField value={query} onValueChange={setQuery} aria-label="Search addons" placeholder="Search addons" autoFocus />
      <ul aria-label="Addons" className="-mx-8 -mt-6 flex max-h-[min(420px,55dvh)] flex-col overflow-y-auto">
        {hits.map((a) => (
          <li key={a.kind} className="flex items-center gap-12 px-8 py-8">
            <IntegrationLogo kind={a.kind} size={34} aria-hidden />
            <span className="flex min-w-0 flex-1 flex-col gap-2">
              <span className="type-ui-medium text-fg">{a.name}</span>
              <span className="type-small text-muted">{a.description}</span>
            </span>
            {a.state === "added" ? (
              <span className="flex shrink-0 items-center gap-6 type-small text-muted">
                <Icon name="check" size={14} />
                Added
              </span>
            ) : (
              <Button size="sm" aria-label={`${a.state === "setup" ? "Set up" : "Add"} ${a.name}`} onClick={() => onPick(a.kind)}>
                {a.state === "setup" ? "Set up" : "Add"}
              </Button>
            )}
          </li>
        ))}
        {hits.length === 0 && <li className="px-8 py-8 type-small text-muted">No addon matches.</li>}
      </ul>
    </Dialog>
  );
}
