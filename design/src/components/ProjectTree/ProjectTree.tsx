import type { HTMLAttributes, ReactNode } from "react";
import { cx } from "../../lib/cx";
import { Icon } from "../../icons/Icon";
import { Badge } from "../Badge/Badge";
import { Braille } from "../Braille/Braille";
import { IconButton } from "../IconButton/IconButton";
import { RequirementIcon, requirementWords, type RequirementStatus } from "../RequirementRow/RequirementRow";

export type ProjectTreeSession = {
  key: string;
  title: string;
  href: string;
  active?: boolean;
  /** A turn is running in it. */
  live?: boolean;
  unread?: number;
  /** Where its spec stands, at worst. None without a spec. */
  status?: RequirementStatus;
  /** "2/4": how much of its spec is proven. */
  fact?: string;
};

export type ProjectTreeBranch = {
  /** Empty where the folder is on none, or has no git. */
  name: string;
  /** Checked out in a folder of its own. */
  worktree?: boolean;
  sessions: ProjectTreeSession[];
};

export type ProjectTreeItem = {
  id: string;
  name: string;
  /** The folder, on hover. */
  folder?: string;
  /** The branch checked out now, shown while it is closed. */
  branch?: string;
  branches: ProjectTreeBranch[];
  /** A "…" menu at the end of its row. */
  menu?: ReactNode;
};

export type ProjectTreeProps = {
  projects: ProjectTreeItem[];
  /** Ids of the open projects. */
  expanded: ReadonlySet<string>;
  onToggle: (id: string, open: boolean) => void;
  onOpenProject: () => void;
  /** Starts a conversation on a branch; an empty name is the folder as it is. */
  onNewSession: (projectId: string, branch: string) => void;
  /** Shows a delete button on a conversation's hover and focus. The caller confirms and removes it. */
  onDeleteSession?: (projectId: string, key: string) => void;
} & Omit<HTMLAttributes<HTMLElement>, "onToggle">;

const NO_BRANCH = "No branch";
const newOn = (branch: string) => (branch ? `New conversation on ${branch}` : "New conversation");

/** The delete button takes the place of what a row ends with. */
const GIVES_WAY = "group-focus-within/row:hidden group-hover/row:hidden";

/** The one thing worth a glance: that it needs the person, that it works, or where its spec got to. One not begun is quiet. */
function SessionState({ status, live }: Pick<ProjectTreeSession, "status" | "live">) {
  const works = live && status !== "waiting";
  const words = works ? "Working" : status && status !== "draft" && status !== "agreed" ? requirementWords(status) : undefined;
  return (
    <span title={words} className="flex size-14 shrink-0 items-center justify-center">
      {works ? <Braille className="type-code text-live-text" /> : words && status && <RequirementIcon status={status} />}
      {words && <span className="sr-only">{words}</span>}
    </span>
  );
}

/** The agent's open projects in its column, over its sessions: each with its conversations under the branch they work on. */
export function ProjectTree({ projects, expanded, onToggle, onOpenProject, onNewSession, onDeleteSession, className, ...rest }: ProjectTreeProps) {
  return (
    <section aria-label="Projects" className={cx("flex min-h-0 flex-col", className)} {...rest}>
      <header className="flex h-24 shrink-0 items-center justify-between px-10">
        <h2 className="type-mono-xs text-faint">Projects</h2>
        <IconButton size="sm" variant="ghost" icon="plus" aria-label="Open a project" title="Open a project" onClick={onOpenProject} />
      </header>
      <div className="flex min-h-0 flex-col gap-4 overflow-y-auto pt-4 scrollbar-none">
        {projects.map((p) => {
          const open = expanded.has(p.id);
          return (
            <div key={p.id} role="group" aria-label={p.name} className="shrink-0">
              <div className="group/project flex h-30 items-center rounded-lg pr-4 text-muted transition-colors hover:bg-surface/60 hover:text-fg">
                <button type="button" aria-expanded={open} title={p.folder} onClick={() => onToggle(p.id, !open)} className="flex h-full min-w-0 flex-1 items-center gap-6 rounded-lg pr-10 pl-6 text-left">
                  <Icon name="chevron-right" size={12} className={cx("shrink-0 text-faint transition-transform", open && "rotate-90")} />
                  <span className="min-w-0 flex-1 truncate type-ui-medium text-fg">{p.name}</span>
                  {!open && p.branch && <span className="max-w-96 shrink-0 truncate type-mono-xs text-faint">{p.branch}</span>}
                </button>
                {p.menu && <span className="opacity-0 transition-opacity group-focus-within/project:opacity-100 group-hover/project:opacity-100">{p.menu}</span>}
              </div>
              {open && (
                <div className="flex flex-col gap-4 pb-6">
                  {p.branches.map((b) => (
                    <div key={b.name} role="group" aria-label={b.name || NO_BRANCH}>
                      <div className="flex h-24 items-center gap-6 pr-4 pl-24 type-mono-xs text-faint">
                        <Icon name="git-branch" size={11} className="shrink-0" />
                        <span title={b.name || NO_BRANCH} className="min-w-0 truncate">
                          {b.name || NO_BRANCH}
                        </span>
                        {b.worktree && <Badge title="In a worktree of its own">wt</Badge>}
                        <IconButton size="sm" variant="ghost" icon="plus" aria-label={newOn(b.name)} title={newOn(b.name)} className="ml-auto" onClick={() => onNewSession(p.id, b.name)} />
                      </div>
                      {b.sessions.map((s) => (
                        <div key={s.key} className="group/row relative">
                        <a
                          href={s.href}
                          aria-current={s.active ? "page" : undefined}
                          className={cx("flex h-30 items-center gap-8 rounded-lg pr-10 pl-24 transition-colors", s.active ? "bg-surface text-fg" : "text-muted hover:bg-surface/60 hover:text-soft")}
                        >
                          <SessionState status={s.status} live={s.live} />
                          <span className={cx("min-w-0 flex-1 truncate", s.active ? "type-ui-medium" : "type-ui")}>{s.title}</span>
                          {!!s.unread && (
                            <Badge tone="rank" aria-label={`${s.unread} unread`} className={cx(onDeleteSession && GIVES_WAY)}>
                              {s.unread > 99 ? "99+" : s.unread}
                            </Badge>
                          )}
                          {s.fact && <span className={cx("shrink-0 type-mono-xs text-faint", onDeleteSession && GIVES_WAY)}>{s.fact}</span>}
                          {/* Holds the button's room while it shows, so a long title is cut before it. */}
                          {onDeleteSession && <span aria-hidden className="hidden w-20 shrink-0 group-focus-within/row:block group-hover/row:block" />}
                        </a>
                        {onDeleteSession && (
                          <button
                            type="button"
                            aria-label={`Delete ${s.title}`}
                            title="Delete conversation"
                            onClick={() => onDeleteSession(p.id, s.key)}
                            className="absolute top-1/2 right-6 grid size-24 -translate-y-1/2 place-items-center rounded-md text-faint opacity-0 transition-[opacity,color,background-color] group-focus-within/row:opacity-100 group-hover/row:opacity-100 hover:bg-raised hover:text-failed focus-visible:opacity-100"
                          >
                            <Icon name="trash" size={13} />
                          </button>
                        )}
                        </div>
                      ))}
                    </div>
                  ))}
                </div>
              )}
            </div>
          );
        })}
      </div>
    </section>
  );
}
