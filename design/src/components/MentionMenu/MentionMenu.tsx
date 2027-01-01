import type { ComponentProps, HTMLAttributes } from "react";
import { Icon } from "../../icons/Icon";
import { Sigil } from "../../brand/Sigil/Sigil";
import { cx } from "../../lib/cx";
import type { Look } from "../../lib/face";
import { Avatar } from "../Avatar/Avatar";
import { HighlightMatch } from "../Picker/Picker";
import { suggestRow, useActiveInView } from "../../lib/suggestList";

/** An agent or person to mention, an entity of the chat's agent, or something of the open project. */
export type MentionMenuItem = MentionMenuMember | MentionMenuEntity | MentionMenuProjectItem;

export type MentionMenuMember = {
  kind: "agent" | "person";
  /** What follows the "@": an agent id or a username. */
  id: string;
  name: string;
  /** An agent that is not healthy says so here ("restarting"); a person's role may go here too. */
  hint?: string;
  /** The agent's own picture or the person's photo. */
  imageSrc?: string;
  /** A person's account and the face they saved. */
  userId?: string;
  look?: Look | null;
};

/** One entity of the chat's agent: what `[[kind:name]]` addresses. */
export type MentionMenuEntity = {
  kind: "artifact" | "function" | "skill" | "task" | "memory";
  /** The entity's own name, as the link addresses it. */
  name: string;
  /** What the row says quietly on the right: the kind, or a skill's scope. */
  note?: string;
};

/** Something of a project: a file, a folder, or a command that ran in it. */
export type MentionMenuProjectItem = {
  kind: "path" | "folder" | "run";
  /** The path, or the command's id. */
  id: string;
  /** The path, or the command. */
  name: string;
  /** Quietly on the right: how the command ended. */
  note?: string;
};

function isMember(item: MentionMenuItem): item is MentionMenuMember {
  return item.kind === "agent" || item.kind === "person";
}

function keyOf(item: MentionMenuItem) {
  return "id" in item ? `${item.kind}:${item.id}` : `entity:${item.kind}:${item.name}`;
}

export type MentionMenuProps = {
  /** What the list is of: "Agents and people" or "Links". */
  label: string;
  /** Entries matching what was typed after "@" or "[[". */
  items: MentionMenuItem[];
  query: string;
  /** Index of the highlighted row. */
  active: number;
  onPick: (item: MentionMenuItem) => void;
  /** The pointer moved onto a row: it takes the highlight from the keys. */
  onActiveChange?: (index: number) => void;
  /** Rows a thumb can hit. */
  touch?: boolean;
  /** Said when nothing matches, before "Enter sends it as text". */
  emptyText?: string;
  /** The composer's text field controls this list via aria-activedescendant. */
  id: string;
} & Omit<HTMLAttributes<HTMLDivElement>, "id">;

/**
 * The menu the composer opens while a mention or a "[[" link is typed, filtered as you type. Built
 * like the slash menu (SkillMenu); the composer is its frame and owns the keys (↑ ↓ Tab Enter Esc).
 */
export function MentionMenu({ label, items, query, active, onPick, onActiveChange, touch, id, emptyText, className, ...rest }: MentionMenuProps) {
  const list = useActiveInView(active, items.length);
  return (
    <div className={cx("flex min-h-0 flex-col", className)} {...rest}>
      {items.length === 0 ? (
        <p id={id} role="status" className="px-14 py-12 type-small text-muted">
          {emptyText ?? `Nothing matches “${query}”.`} Enter sends it as text.
        </p>
      ) : (
        <div ref={list} id={id} role="listbox" aria-label={label} className="relative flex max-h-240 flex-col overflow-y-auto p-6">
          {items.map((item, i) => (
            <div
              key={keyOf(item)}
              id={`${id}-${i}`}
              role="option"
              aria-selected={i === active}
              // The text field keeps the focus; the pick waits for the click, so a finger can scroll.
              onPointerDown={(e) => e.preventDefault()}
              onMouseDown={(e) => e.preventDefault()}
              onPointerMove={() => i !== active && onActiveChange?.(i)}
              onClick={() => onPick(item)}
              className={cx("flex shrink-0 gap-8", suggestRow(i === active, touch))}
            >
              {isMember(item) ? <MemberRow item={item} query={query} /> : <EntityRow item={item} query={query} />}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

/** An agent (its sigil) or a person (their face), the name strong and the handle quiet. */
function MemberRow({ item, query }: { item: MentionMenuMember; query: string }) {
  return (
    <>
      {item.kind === "agent" ? (
        <Sigil size="sm" agentId={item.id} image={item.imageSrc} />
      ) : (
        <Avatar name={item.id} userId={item.userId} look={item.look} src={item.imageSrc} size="xs" square />
      )}
      <span className="min-w-0 truncate type-ui text-fg">
        <HighlightMatch text={item.name} query={query} />
      </span>
      <span className="min-w-0 truncate type-code text-muted">
        @<HighlightMatch text={item.id} query={query} />
      </span>
      {item.hint && <span className="ml-auto shrink-0 type-mono-xs text-faint">{item.hint}</span>}
    </>
  );
}

const ENTITY_ICON: Record<(MentionMenuEntity | MentionMenuProjectItem)["kind"], ComponentProps<typeof Icon>["name"]> = {
  artifact: "file",
  function: "functions",
  skill: "skills",
  task: "tasks",
  memory: "memory",
  path: "file",
  folder: "folder",
  run: "square-terminal",
};

/** An entity of the chat's agent: the kind's icon, the name strong, the note quiet. */
function EntityRow({ item, query }: { item: MentionMenuEntity | MentionMenuProjectItem; query: string }) {
  return (
    <>
      <Icon name={ENTITY_ICON[item.kind]} size={14} tone="faint" />
      <span className="min-w-0 truncate type-code text-fg">
        <HighlightMatch text={item.name} query={query} />
      </span>
      {item.note && <span className="ml-auto shrink-0 type-mono-xs text-faint">{item.note}</span>}
    </>
  );
}
