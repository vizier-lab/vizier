/** How a whole line of a message is drawn. */
export type LineLook = "heading" | "list" | "quote" | "fence";
/** How a stretch of a line is drawn. `mark` is the Markdown itself: the asterisks, not the words. */
export type SpanLook = "mark" | "strong" | "em" | "strike" | "code" | "link";

export type MarkedSpan = { from: number; to: number; look: SpanLook };
export type MarkedLine = {
  look?: LineLook;
  /** The ends of a fenced block, which has rounded corners there. */
  first?: boolean;
  last?: boolean;
  spans: MarkedSpan[];
};

// Styling is a nicety: a pasted log is not worth a slow key press.
const MAX_TEXT = 60_000;
const MAX_LINE = 4_000;

const PUNCTUATION = /[\p{P}\p{S}]/u;
const FENCE = /^\s*(`{3,}|~{3,})(.*)$/;

type Run = { char: string; at: number; left: number; size: number; opens: boolean; closes: boolean };

/** Where the Markdown in a line's text starts and ends. */
function inline(text: string, start: number): MarkedSpan[] {
  const spans: MarkedSpan[] = [];
  if (text.length > MAX_LINE) return spans;
  const add = (from: number, to: number, look: SpanLook) => to > from && spans.push({ from, to, look });
  const runs: Run[] = [];
  // A link's address, passed over when its words have been read.
  let skip: { from: number; to: number } | null = null;

  for (let i = start; i < text.length; ) {
    if (skip && i === skip.from) {
      i = skip.to;
      skip = null;
      continue;
    }
    const char = text[i];
    const rest = text.slice(i);

    if (char === "\\" && i + 1 < text.length && /[!-/:-@[-`{-~]/.test(text[i + 1])) {
      add(i, i + 1, "mark");
      i += 2;
      continue;
    }

    if (char === "`") {
      const size = /^`+/.exec(rest)![0].length;
      const close = [...text.slice(i + size).matchAll(/`+/g)].find((m) => m[0].length === size);
      if (close) {
        const end = i + size + close.index;
        add(i, i + size, "mark");
        add(i + size, end, "code");
        add(end, end + size, "mark");
        i = end + size;
      } else i += size;
      continue;
    }

    // `[[kind:name]]` and bare addresses are read whole: an underscore in one is not a mark.
    const whole = /^\[\[[^\]\n]+\]\]/.exec(rest) ?? /^https?:\/\/[^\s<>]*[^\s<>.,:;!?)*_~'"]/.exec(rest);
    if (whole) {
      i += whole[0].length;
      continue;
    }

    if (char === "[" && !skip) {
      const link = /^\[([^[\]]+)\](\([^()\s]*(?:\s+"[^"]*")?\))/.exec(rest);
      if (link) {
        const words: number = i + 1;
        const end: number = words + link[1].length;
        add(i, words, "mark");
        add(words, end, "link");
        skip = { from: end, to: end + 1 + link[2].length };
        add(skip.from, skip.to, "mark");
        i = words;
        continue;
      }
    }

    if (char === "*" || char === "_" || char === "~") {
      let size = 1;
      while (text[i + size] === char) size++;
      const before = text[i - 1] ?? " ";
      const after = text[i + size] ?? " ";
      const [spaceBefore, spaceAfter] = [/\s/.test(before), /\s/.test(after)];
      const [markBefore, markAfter] = [PUNCTUATION.test(before), PUNCTUATION.test(after)];
      const leading = !spaceAfter && (!markAfter || spaceBefore || markBefore);
      const trailing = !spaceBefore && (!markBefore || spaceAfter || markAfter);
      const run: Run = {
        char,
        at: i,
        left: size,
        size,
        // An underscore inside a word (`my_file_name`) is part of it.
        opens: char === "_" ? leading && (!trailing || markBefore) : leading,
        closes: char === "_" ? trailing && (!leading || markAfter) : trailing,
      };
      i += size;
      if (char === "~" && size > 2) continue;
      if (run.closes) close(run);
      if (run.opens && run.left) runs.push(run);
      continue;
    }
    i++;
  }
  return spans;

  function close(run: Run) {
    for (let r = runs.length - 1; r >= 0 && run.left; r--) {
      const open = runs[r];
      if (open.char !== run.char) continue;
      if (run.char === "~" && open.size !== run.size) continue;
      // CommonMark's "multiple of 3" rule, which keeps `**a*b**` one bold stretch.
      if (run.char !== "~" && (open.closes || run.opens) && (open.size + run.size) % 3 === 0 && (open.size % 3 || run.size % 3)) continue;
      const used = run.char === "~" ? run.size : open.left >= 2 && run.left >= 2 ? 2 : 1;
      const from = open.at + open.left;
      const to = run.at + run.size - run.left;
      add(from - used, from, "mark");
      add(from, to, run.char === "~" ? "strike" : used === 2 ? "strong" : "em");
      add(to, to + used, "mark");
      open.left -= used;
      run.left -= used;
      runs.length = open.left ? r + 1 : r;
      r = runs.length;
    }
  }
}

/**
 * Finds the Markdown in a message, line by line, without changing a character of it. It only
 * decides how the box is painted, so what it doesn't know (a table, a formula) is left plain.
 */
export function markdownMarks(lines: readonly string[]): MarkedLine[] {
  if (lines.reduce((n, l) => n + l.length, 0) > MAX_TEXT) return lines.map(() => ({ spans: [] }));
  let fence: string | null = null;
  const marked = lines.map((text): MarkedLine => {
    const edge = FENCE.exec(text);
    const all: MarkedSpan[] = text ? [{ from: 0, to: text.length, look: "mark" }] : [];
    if (fence) {
      const closes = edge && edge[1][0] === fence[0] && edge[1].length >= fence.length && !edge[2].trim();
      if (!closes) return { look: "fence", spans: [] };
      fence = null;
      return { look: "fence", last: true, spans: all };
    }
    if (edge && !(edge[1][0] === "`" && edge[2].includes("`"))) {
      fence = edge[1];
      return { look: "fence", first: true, spans: all };
    }
    if (/^ {0,3}([-*_])(?:\s*\1){2,}\s*$/.test(text)) return { spans: all };

    const lead = (pattern: RegExp, look?: LineLook): MarkedLine | null => {
      const size = pattern.exec(text)?.[0].length;
      return size ? { look, spans: [{ from: 0, to: size, look: "mark" }, ...inline(text, size)] } : null;
    };
    return (
      lead(/^ {0,3}#{1,6}(?:\s+|$)/, "heading") ??
      lead(/^ {0,3}(?:>\s?)+/, "quote") ??
      lead(/^\s*(?:[-*+]|\d{1,9}[.)])\s+(?:\[[ xX]\]\s+)?/, "list") ?? { spans: inline(text, 0) }
    );
  });
  // Still being written: the block ends where the message does.
  if (fence) marked[marked.length - 1].last = true;
  return marked;
}
