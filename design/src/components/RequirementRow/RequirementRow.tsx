import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { Button } from "../Button/Button";
import { EntryRow } from "../EntryRow/EntryRow";

export type RequirementState = "ready" | "needs_key" | "needs_token" | "needs_value";

export type RequirementRowProps = {
  icon: IconName;
  name: string;
  /** Names that are identifiers (an MCP server, a secret) are set in mono. */
  mono?: boolean;
  /** What the file says it is for. */
  purpose?: string;
  state: RequirementState;
  /** Create was refused while this was missing: the state turns to a problem. */
  refused?: boolean;
  /** Taken out of this import from its form: drawn off, with a way to bring it back. */
  removed?: boolean;
  /** The button's words before it is set up: "Set up", or "Set value" for a secret. */
  setUpLabel?: string;
  onSetUp: () => void;
};

const WORDS: Record<Exclude<RequirementState, "ready">, string> = {
  needs_key: "Needs its API key",
  needs_token: "Needs its token",
  needs_value: "Needs a value",
};

/**
 * Something an imported agent needs from this install (X122): an integration's key or a secret's
 * value, which never travel in the file. Its button opens the form the person already knows.
 */
export function RequirementRow({ icon, name, mono, purpose, state, refused, removed, setUpLabel = "Set up", onSetUp }: RequirementRowProps) {
  const ready = state === "ready";
  if (removed)
    return (
      <EntryRow
        lead={<Icon name={icon} />}
        name={name}
        mono={mono}
        detail={purpose}
        fact="Not imported"
        off
        action={
          <Button size="sm" onClick={onSetUp} aria-label={`Add back ${name}`}>
            Add back
          </Button>
        }
      />
    );
  return (
    <EntryRow
      lead={<Icon name={icon} />}
      name={name}
      mono={mono}
      detail={purpose}
      fact={ready ? undefined : WORDS[state]}
      tone={ready ? undefined : refused ? "failed" : "waiting"}
      action={
        <Button size="sm" onClick={onSetUp} aria-label={`${ready ? "Edit" : setUpLabel} ${name}`}>
          {ready ? "Edit" : setUpLabel}
        </Button>
      }
    />
  );
}
