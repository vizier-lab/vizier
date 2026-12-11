import { describe, expect, it } from "vitest";
import { hit, type DragTarget, type Dragged } from "./railDrag";

// A rail: tile a (0–42), folder f closed (52–94), tile b (104–146).
const row = (key: string, top: number, type: DragTarget["type"] = "tile", extra: Partial<DragTarget> = {}): DragTarget => ({
  key,
  type,
  top,
  height: 42,
  ...extra,
});
const list = [row("agent:a", 0), row("folder:f", 52, "folder"), row("agent:b", 104)];
const tile = (key: string, extra: Partial<Dragged> = {}): Dragged => ({ key, isFolder: false, ...extra });

describe("hit", () => {
  it("groups over the middle of a tile", () => {
    expect(hit(21, tile("agent:b"), list)).toEqual({ type: "group", target: "agent:a" });
    expect(hit(15, tile("agent:b"), list)).toEqual({ type: "group", target: "agent:a" });
  });

  it("reorders over the outer thirds, before the top and after the bottom", () => {
    expect(hit(5, tile("agent:b"), list)).toEqual({ type: "reorder", target: "agent:a", place: "before" });
    expect(hit(38, tile("agent:b"), list)).toEqual({ type: "reorder", target: "agent:a", place: "after" });
  });

  it("adds to a closed folder over its middle", () => {
    expect(hit(73, tile("agent:a"), list)).toEqual({ type: "add", folder: "folder:f" });
  });

  it("reorders in the gap by the nearest tile", () => {
    expect(hit(47, tile("agent:b"), [row("agent:a", 0), row("agent:c", 60)])).toEqual({ type: "reorder", target: "agent:a", place: "after" });
    expect(hit(56, tile("agent:b"), [row("agent:a", 0), row("agent:c", 60)])).toEqual({ type: "reorder", target: "agent:c", place: "before" });
  });

  it("uses the nearest tile past either end", () => {
    expect(hit(-30, tile("agent:b"), list)).toEqual({ type: "reorder", target: "agent:a", place: "before" });
    expect(hit(400, tile("agent:a"), list)).toEqual({ type: "reorder", target: "agent:b", place: "after" });
  });

  it("never groups or adds a folder: it only reorders", () => {
    const dragged: Dragged = { key: "folder:f", isFolder: true };
    expect(hit(10, dragged, list)).toEqual({ type: "reorder", target: "agent:a", place: "before" });
    expect(hit(125, dragged, list)).toEqual({ type: "reorder", target: "agent:b", place: "after" });
  });

  it("is never dropped on itself", () => {
    expect(hit(21, tile("agent:a"), [row("agent:a", 0)])).toBeNull();
  });

  it("offers nothing when there is nothing to drop on", () => {
    expect(hit(10, tile("agent:a"), [])).toBeNull();
  });

  it("skips a tile that is still being created", () => {
    const targets = [row("agent:a", 0, "tile", { pending: true }), row("agent:b", 52)];
    expect(hit(21, tile("agent:c"), targets)).toEqual({ type: "reorder", target: "agent:b", place: "before" });
  });

  describe("an open folder", () => {
    const open = [
      row("agent:a", 0),
      row("folder:f", 52, "header", { height: 20 }),
      row("agent:x", 80, "member", { parent: "folder:f" }),
      row("agent:y", 130, "member", { parent: "folder:f" }),
      row("agent:b", 190),
    ];

    it("reorders before the folder on the top half of its header and adds on the bottom half", () => {
      expect(hit(55, tile("agent:b"), open)).toEqual({ type: "reorder", target: "folder:f", place: "before" });
      expect(hit(68, tile("agent:b"), open)).toEqual({ type: "add", folder: "folder:f" });
    });

    it("only reorders over a member, even the middle", () => {
      expect(hit(101, tile("agent:b"), open)).toEqual({ type: "reorder", target: "agent:x", place: "after" });
      expect(hit(130 + 21, tile("agent:b"), open)).toEqual({ type: "reorder", target: "agent:y", place: "after" });
    });

    it("keeps a folder out of another folder", () => {
      const folder: Dragged = { key: "folder:g", isFolder: true };
      const result = hit(101, folder, open);
      expect(result).not.toEqual(expect.objectContaining({ target: "agent:x" }));
    });

    it("does not offer a folder its own members", () => {
      const folder: Dragged = { key: "folder:f", isFolder: true };
      expect(hit(101, folder, open)).not.toEqual(expect.objectContaining({ target: "agent:x" }));
    });

    it("does not offer a lone tile the folder it is leaving", () => {
      const lone = [row("folder:f", 52, "header", { height: 20 }), row("agent:x", 80, "member", { parent: "folder:f" }), row("agent:b", 140)];
      const dragged = tile("agent:x", { parent: "folder:f", parentSize: 1 });
      expect(hit(60, dragged, lone)).toEqual({ type: "reorder", target: "agent:b", place: "before" });
    });

    it("lets a tile reorder inside its own folder", () => {
      expect(hit(135, tile("agent:x", { parent: "folder:f", parentSize: 2 }), open)).toEqual({ type: "reorder", target: "agent:y", place: "before" });
    });
  });
});
