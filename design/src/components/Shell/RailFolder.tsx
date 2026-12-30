import { Sigil } from "../../brand/Sigil/Sigil";
import type { RailItem } from "./Rail";

/** What a folder holds, for its tooltip and accessible name: "4 agents", "1 app". */
export function folderLabel(tiles: readonly RailItem[]): string {
  const apps = tiles[0]?.kind === "app";
  const noun = apps ? "app" : "agent";
  return `${tiles.length} ${noun}${tiles.length === 1 ? "" : "s"}`;
}

/** The unread replies of everything inside. */
export function folderUnread(tiles: readonly RailItem[]): number {
  return tiles.reduce((sum, t) => sum + (t.kind === "app" ? (t.count ?? 0) : (t.unread ?? 0)), 0);
}

/**
 * A closed folder's picture: its first four tiles small (three and a count when there are more),
 * so the folder tells what is in it. Agents are drawn by `Sigil`, so a profile shows here too.
 */
export function FolderFace({ tiles }: { tiles: readonly RailItem[] }) {
  const more = tiles.length > 4;
  const shown = more ? tiles.slice(0, 3) : tiles;
  return (
    <span aria-hidden data-no-portrait className="grid size-full grid-cols-[15px_15px] auto-rows-[15px] content-center justify-center gap-3">
      {shown.map((t) =>
        t.kind === "app" ? (
          <span
            key={`app:${t.appId}`}
            className="grid size-15 place-items-center rounded-xs border border-border-strong bg-ground type-mono-xs-medium text-soft"
          >
            {Array.from(t.name.trim())[0]?.toUpperCase() ?? "?"}
          </span>
        ) : (
          <Sigil key={`agent:${t.agentId}`} size="mini" agentId={t.agentId} image={t.imageSrc} />
        ),
      )}
      {more && (
        <span className="grid size-15 place-items-center rounded-xs border border-dashed border-border-strong type-mono-xs-medium text-muted">
          +{tiles.length - 3}
        </span>
      )}
    </span>
  );
}
