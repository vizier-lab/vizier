import { useLayoutEffect, useRef } from "react";
import { flushSync } from "react-dom";
import { baseKeymap } from "@tiptap/pm/commands";
import { history, redo, undo } from "@tiptap/pm/history";
import { keymap } from "@tiptap/pm/keymap";
import { Fragment, Schema, Slice, type Node } from "@tiptap/pm/model";
import { EditorState, Plugin, Selection, type Transaction } from "@tiptap/pm/state";
import { Decoration, DecorationSet, EditorView } from "@tiptap/pm/view";
import { cx } from "../../lib/cx";
import { markdownMarks, type LineLook, type SpanLook } from "./markdownMarks";

/** Plain text, a paragraph per line: there is nothing here that could rewrite what was typed. */
const schema = new Schema({
  nodes: {
    doc: { content: "line+" },
    // `pre`: every space and tab counts.
    line: { content: "text*", whitespace: "pre", parseDOM: [{ tag: "p" }], toDOM: () => ["p", 0] },
    text: {},
  },
});

const plain = (text: string) => text.replace(/\r\n?/g, "\n");
const linesOf = (text: string) => plain(text).split("\n").map((line) => schema.node("line", null, line ? schema.text(line) : undefined));
const textOf = (doc: Node) => doc.textBetween(0, doc.content.size, "\n");
const sliceOf = (text: string) => new Slice(Fragment.from(linesOf(text)), 1, 1);

const LINE: Record<LineLook, string> = {
  heading: "type-heading max-lg:type-touch-field max-lg:font-semibold",
  // Hangs, so a long item's next row starts under its words.
  list: "pl-14 -indent-14",
  quote: "border-l-2 border-border-strong pl-12 text-muted",
  fence: "bg-raised px-10 type-code-block text-soft",
};
const SPAN: Record<SpanLook, string> = {
  mark: "font-normal text-faint not-italic no-underline",
  strong: "font-semibold",
  em: "italic",
  strike: "line-through",
  code: "rounded-xs bg-raised px-4 type-code text-soft",
  link: "text-accent underline underline-offset-2",
};

function paint(doc: Node): DecorationSet {
  const lines: string[] = [];
  doc.forEach((line) => void lines.push(line.textContent));
  const marked = markdownMarks(lines);
  const all: Decoration[] = [];
  doc.forEach((line, at, i) => {
    const { look, first, last, spans } = marked[i];
    if (look) all.push(Decoration.node(at, at + line.nodeSize, { class: cx(LINE[look], first && "rounded-t-sm pt-4", last && "rounded-b-sm pb-4") }));
    for (const s of spans) all.push(Decoration.inline(at + 1 + s.from, at + 1 + s.to, { class: SPAN[s.look] }));
  });
  return DecorationSet.create(doc, all);
}

const markdown = new Plugin<DecorationSet>({
  state: {
    init: (_, state) => paint(state.doc),
    apply: (tr, painted) => (tr.docChanged ? paint(tr.doc) : painted),
  },
  props: {
    decorations(state) {
      return this.getState(state);
    },
  },
});

const PLUGINS = [markdown, history(), keymap({ "Mod-z": undo, "Shift-Mod-z": redo, "Mod-y": redo }), keymap(baseKeymap)];

/** A new state rather than an edit: undo must not bring back another conversation's draft. */
function stateOf(text: string) {
  const doc = schema.node("doc", null, linesOf(text));
  return EditorState.create({ doc, selection: Selection.atEnd(doc), plugins: PLUGINS });
}

const views = new WeakMap<HTMLElement, EditorView>();

/** The text field of the composer inside `root`. */
export const messageField = (root: ParentNode | null | undefined) => root?.querySelector<HTMLElement>("[data-message-field]") ?? null;

/** Puts the person back in the message box where they left off, or at the end of the text. */
export function focusMessageField(root: ParentNode | null | undefined, at?: "end") {
  const field = messageField(root);
  const view = field && views.get(field);
  if (!view) return;
  if (at === "end") view.dispatch(view.state.tr.setSelection(Selection.atEnd(view.state.doc)).scrollIntoView());
  view.focus();
}

type Props = {
  value: string;
  onValueChange: (value: string) => void;
  /** Sees every key first. True when it was used. */
  onKeyDown: (e: KeyboardEvent) => boolean;
  label: string;
  placeholder: string;
  disabled: boolean;
  /** The menu the text has opened, and the row of it that is highlighted. */
  listId?: string;
  activeId?: string;
  className?: string;
  fieldClassName?: string;
};

/**
 * The composer's text. Markdown is styled where it stands, marks included, so what is seen is
 * exactly what is sent.
 */
export function MessageField(props: Props) {
  const { value, label, placeholder, disabled, listId, activeId, className, fieldClassName } = props;
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const latest = useRef(props);
  useLayoutEffect(() => {
    latest.current = props;
  });

  useLayoutEffect(() => {
    const show = (text: string) => {
      if (textOf(made.state.doc) !== plain(text)) made.updateState(stateOf(text));
    };
    const insert = (tr: Transaction, text: string) => made.dispatch(tr.replaceSelection(sliceOf(text)).scrollIntoView());
    /** Shift+Enter, and every key the composer has a use for. */
    const used = (e: KeyboardEvent) => {
      // Enter picks the word while Japanese or Chinese is being composed.
      if (e.isComposing || e.keyCode === 229) return false;
      if (latest.current.onKeyDown(e)) return true;
      if (e.key !== "Enter") return false;
      e.preventDefault();
      insert(made.state.tr, "\n");
      return true;
    };
    const made: EditorView = new EditorView(host.current, {
      state: stateOf(latest.current.value),
      dispatchTransaction(tr) {
        made.updateState(made.state.apply(tr));
        if (!tr.docChanged) return;
        // At once, so a slow render can't put back the text from before the last key.
        flushSync(() => latest.current.onValueChange(textOf(made.state.doc)));
        // The host may have kept something else.
        if (!made.isDestroyed) show(latest.current.value);
      },
      // A phone's keyboard has no key of its own for Enter: ProseMirror works it out and says so here.
      handleKeyDown: (_, e) => used(e),
      clipboardTextSerializer: (slice) => slice.content.textBetween(0, slice.content.size, "\n"),
      handleDrop(v, e, _slice, moved) {
        const at = v.posAtCoords({ left: e.clientX, top: e.clientY });
        const text = e.dataTransfer?.getData("text/plain");
        if (moved || !at || !text) return false;
        insert(v.state.tr.setSelection(Selection.near(v.state.doc.resolve(at.pos))), text);
        return true;
      },
      handleDOMEvents: {
        keydown(_, e) {
          if (used(e)) return true;
          // ProseMirror would claim these, and the app has its own use for them.
          return e.key === "Escape" || ((e.ctrlKey || e.metaKey) && !e.altKey && /^[bi]$/i.test(e.key));
        },
        // Nor may the browser make the text bold itself.
        beforeinput(_, e) {
          if (!e.inputType?.startsWith("format")) return false;
          e.preventDefault();
          return true;
        },
        // Only ever the words. Files are the host's, which hears of them as the event goes up.
        paste(v, e) {
          const text = e.clipboardData?.getData("text/plain");
          e.preventDefault();
          if (text && v.editable) insert(v.state.tr, text);
          return true;
        },
        drop: (_, e) => !!e.dataTransfer?.files.length,
      },
    });
    view.current = made;
    views.set(made.dom, made);
    return () => {
      view.current = null;
      made.destroy();
    };
  }, []);

  useLayoutEffect(() => {
    view.current?.setProps({
      editable: () => !disabled,
      attributes: {
        "data-message-field": "",
        role: listId ? "combobox" : "textbox",
        "aria-label": label,
        ...(disabled && { "aria-disabled": "true" }),
        ...(listId ? { "aria-expanded": "true", "aria-controls": listId } : { "aria-multiline": "true", "aria-placeholder": placeholder }),
        ...(activeId && { "aria-activedescendant": activeId }),
        class: cx(
          "relative max-h-240 min-h-24 overflow-y-auto type-body-para break-words whitespace-pre-wrap text-fg caret-(--composer-edge) outline-none [font-variant-ligatures:none]",
          fieldClassName,
          disabled && "cursor-not-allowed",
        ),
      },
    });
  }, [label, placeholder, disabled, listId, activeId, fieldClassName]);

  useLayoutEffect(() => {
    const v = view.current;
    if (v && textOf(v.state.doc) !== plain(value)) v.updateState(stateOf(value));
  }, [value]);

  return (
    // The placeholder shares the text's cell, so the box is as high as either needs.
    <div className={cx("grid min-w-0 grid-cols-[minmax(0,1fr)] *:col-start-1 *:row-start-1", className)}>
      {!value && (
        <span aria-hidden className={cx("pointer-events-none type-body-para text-faint", fieldClassName)}>
          {placeholder}
        </span>
      )}
      <div ref={host} className="min-w-0" />
    </div>
  );
}
