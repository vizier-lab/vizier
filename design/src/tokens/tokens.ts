/**
 * Token names and descriptions, for the Foundations pages and anything that
 * needs to list tokens. Values are NOT here: they live only in tokens.css and
 * are read from CSS at runtime (getComputedStyle), so nothing is written twice.
 */

export type TokenGroup = "bg" | "line" | "dot" | "text" | "fill" | "state" | "data" | "code" | "hue" | "agent";

export type ColorToken = {
  /** Design name, e.g. "bg/surface". */
  name: string;
  /** CSS custom property, e.g. "--vz-surface". */
  cssVar: string;
  /** Tailwind colour name: `bg-<tw>`, `text-<tw>`, `border-<tw>`. */
  tw: string;
  group: TokenGroup;
  description: string;
};

export const colorTokens: ColorToken[] = [
  { name: "bg/ground", cssVar: "--vz-ground", tw: "ground", group: "bg", description: "Page background" },
  { name: "bg/sidebar", cssVar: "--vz-sidebar", tw: "sidebar", group: "bg", description: "Sidebar, settings rail and side panels" },
  { name: "bg/shell", cssVar: "--vz-shell", tw: "shell", group: "bg", description: "The app frame: the rail and the context sidebar" },
  { name: "bg/panel", cssVar: "--vz-panel", tw: "panel", group: "bg", description: "The inset content panel the pages sit on" },
  { name: "bg/surface", cssVar: "--vz-surface", tw: "surface", group: "bg", description: "Cards, panels, chat bubbles, trail" },
  { name: "bg/raised", cssVar: "--vz-raised", tw: "raised", group: "bg", description: "Inputs, hovered rows, menus" },
  { name: "bg/pressed", cssVar: "--vz-pressed", tw: "pressed", group: "bg", description: "Secondary, ghost and row controls while pressed (hover is bg/raised)" },
  { name: "bg/deck", cssVar: "--vz-deck", tw: "deck", group: "bg", description: "The composer's back panel: a step toward the text from the composer, in both themes" },
  { name: "line/border", cssVar: "--vz-border", tw: "border", group: "line", description: "Dividers and card edges" },
  { name: "line/border-strong", cssVar: "--vz-border-strong", tw: "border-strong", group: "line", description: "Input and button edges, timeline spine" },
  { name: "line/focus", cssVar: "--vz-focus", tw: "focus", group: "line", description: "Keyboard focus ring (Focus/ring) on buttons, toggles, tabs, rows and menus. Text entry focus stays emerald: typing is live." },
  { name: "line/border-hover", cssVar: "--vz-border-hover", tw: "border-hover", group: "line", description: "Control edges under the pointer" },
  { name: "dot/unlit", cssVar: "--vz-unlit", tw: "unlit", group: "dot", description: "Unlit sigil dots, tracks, disabled controls" },
  { name: "dot/off", cssVar: "--vz-dot-off", tw: "dot-off", group: "dot", description: "Off dots on LED boards and activity grids" },
  { name: "text/faint", cssVar: "--vz-text-faint", tw: "faint", group: "text", description: "Timestamps, column labels, hints. Never body text" },
  { name: "text/muted", cssVar: "--vz-text-muted", tw: "muted", group: "text", description: "Secondary text, descriptions, inactive nav" },
  { name: "text/soft", cssVar: "--vz-text-soft", tw: "soft", group: "text", description: "Code, table cells, field labels" },
  { name: "text/default", cssVar: "--vz-text", tw: "fg", group: "text", description: "Body and headings" },
  { name: "text/accent", cssVar: "--vz-accent-text", tw: "accent", group: "text", description: "Links and the marker on the open rail tile: the accent where it reads as text, the text in Vizier" },
  { name: "fill/ink", cssVar: "--vz-ink", tw: "ink", group: "fill", description: "Lit dots, primary button fill, switch on" },
  { name: "fill/ink-hover", cssVar: "--vz-ink-hover", tw: "ink-hover", group: "fill", description: "Primary button and ink fills under the pointer" },
  { name: "fill/ink-pressed", cssVar: "--vz-ink-pressed", tw: "ink-pressed", group: "fill", description: "Primary button and ink fills while pressed" },
  { name: "fill/select", cssVar: "--vz-select", tw: "select", group: "fill", description: "The selected row, the active nav item, tab segment and menu page: a wash of the accent, the same grey as bg/raised in Vizier" },
  { name: "fill/select-text", cssVar: "--vz-select-text", tw: "on-select", group: "fill", description: "Text and icons on fill/select" },
  { name: "state/live", cssVar: "--vz-live", tw: "live", group: "state", description: "Emerald: live only. Always paired with a word" },
  { name: "state/live-text", cssVar: "--vz-live-text", tw: "live-text", group: "state", description: "Emerald text on badges, statuses and diffs: 4.5:1 on every ground, a selected row included" },
  { name: "state/rank", cssVar: "--vz-rank", tw: "rank", group: "state", description: "Lapis: owner, superadmin, grants" },
  { name: "state/rank-text", cssVar: "--vz-rank-text", tw: "rank-text", group: "state", description: "Lapis text in badges" },
  { name: "state/rank-bg", cssVar: "--vz-rank-bg", tw: "rank-bg", group: "state", description: "Lapis badge ground" },
  { name: "state/failed", cssVar: "--vz-failed", tw: "failed", group: "state", description: "Ember: failed agents and readers, destructive actions" },
  { name: "state/failed-text", cssVar: "--vz-failed-text", tw: "failed-text", group: "state", description: "Ember text on notices and badges" },
  { name: "state/failed-bg", cssVar: "--vz-failed-bg", tw: "failed-bg", group: "state", description: "Ember notice ground" },
  { name: "state/live-bg", cssVar: "--vz-live-bg", tw: "live-bg", group: "state", description: "Added-line ground" },
  { name: "state/failed-line", cssVar: "--vz-failed-line", tw: "failed-line", group: "state", description: "Ember notice and destructive-button edge" },
  { name: "state/retrying", cssVar: "--vz-retrying", tw: "retrying", group: "state", description: "Amber: retrying with backoff, limits" },
  { name: "state/retrying-bg", cssVar: "--vz-retrying-bg", tw: "retrying-bg", group: "state", description: "Amber notice ground" },
  { name: "state/retrying-line", cssVar: "--vz-retrying-line", tw: "retrying-line", group: "state", description: "Amber notice edge" },
  { name: "state/failed-hover", cssVar: "--vz-failed-hover", tw: "failed-hover", group: "state", description: "Destructive button fill under the pointer" },
  { name: "state/failed-pressed", cssVar: "--vz-failed-pressed", tw: "failed-pressed", group: "state", description: "Destructive button fill while pressed" },
  { name: "state/selection", cssVar: "--vz-selection", tw: "selection", group: "state", description: "Selected text ground" },
  { name: "state/selection-text", cssVar: "--vz-selection-text", tw: "selection-text", group: "state", description: "Selected text letters" },
  { name: "data/graph-edge", cssVar: "--vz-graph-edge", tw: "graph-edge", group: "data", description: "Memory graph links" },
  { name: "data/graph-edge-strong", cssVar: "--vz-graph-edge-strong", tw: "graph-edge-strong", group: "data", description: "Memory graph links of the selected node" },
  { name: "data/chart-1", cssVar: "--vz-chart-1", tw: "chart-1", group: "data", description: "Chart series: dreams" },
  { name: "data/chart-2", cssVar: "--vz-chart-2", tw: "chart-2", group: "data", description: "Chart series: compaction" },
  { name: "data/chart-3", cssVar: "--vz-chart-3", tw: "chart-3", group: "data", description: "Chart series: vision" },
  { name: "data/chart-4", cssVar: "--vz-chart-4", tw: "chart-4", group: "data", description: "Chart series: background" },
  { name: "data/chart-5", cssVar: "--vz-chart-5", tw: "chart-5", group: "data", description: "Chart series: scheduled" },
  { name: "code/keyword", cssVar: "--vz-code-keyword", tw: "code-keyword", group: "code", description: "Keywords in highlighted code" },
  { name: "code/string", cssVar: "--vz-code-string", tw: "code-string", group: "code", description: "Strings in highlighted code" },
  { name: "code/number", cssVar: "--vz-code-number", tw: "code-number", group: "code", description: "Numbers and literals in highlighted code" },
  { name: "code/comment", cssVar: "--vz-code-comment", tw: "code-comment", group: "code", description: "Comments in highlighted code" },
  { name: "code/function", cssVar: "--vz-code-function", tw: "code-function", group: "code", description: "Function and type names in highlighted code" },
  { name: "code/punctuation", cssVar: "--vz-code-punctuation", tw: "code-punctuation", group: "code", description: "Punctuation in highlighted code" },
  { name: "hue/1", cssVar: "--vz-hue-1", tw: "hue-1", group: "hue", description: "Palette hue 1: tool category glyphs, agent sigils and faces. Faint grey in Vizier" },
  { name: "hue/2", cssVar: "--vz-hue-2", tw: "hue-2", group: "hue", description: "Palette hue 2: tool category glyphs, agent sigils and faces. Faint grey in Vizier" },
  { name: "hue/3", cssVar: "--vz-hue-3", tw: "hue-3", group: "hue", description: "Palette hue 3: tool category glyphs, agent sigils and faces. Faint grey in Vizier" },
  { name: "hue/4", cssVar: "--vz-hue-4", tw: "hue-4", group: "hue", description: "Palette hue 4: tool category glyphs, agent sigils and faces. Faint grey in Vizier" },
  { name: "hue/5", cssVar: "--vz-hue-5", tw: "hue-5", group: "hue", description: "Palette hue 5: tool category glyphs, agent sigils and faces. Faint grey in Vizier" },
  { name: "agent/red", cssVar: "--vz-agent-red", tw: "agent-red", group: "agent", description: "The red an owner can give an agent's face: the face's background, with dots in the theme's lightest or darkest color" },
  { name: "agent/orange", cssVar: "--vz-agent-orange", tw: "agent-orange", group: "agent", description: "The orange an owner can give an agent's face: the face's background, with dots in the theme's lightest or darkest color" },
  { name: "agent/yellow", cssVar: "--vz-agent-yellow", tw: "agent-yellow", group: "agent", description: "The yellow an owner can give an agent's face: the face's background, with dots in the theme's lightest or darkest color" },
  { name: "agent/green", cssVar: "--vz-agent-green", tw: "agent-green", group: "agent", description: "The green an owner can give an agent's face: the face's background, with dots in the theme's lightest or darkest color" },
  { name: "agent/cyan", cssVar: "--vz-agent-cyan", tw: "agent-cyan", group: "agent", description: "The cyan an owner can give an agent's face: the face's background, with dots in the theme's lightest or darkest color" },
  { name: "agent/blue", cssVar: "--vz-agent-blue", tw: "agent-blue", group: "agent", description: "The blue an owner can give an agent's face: the face's background, with dots in the theme's lightest or darkest color" },
  { name: "agent/purple", cssVar: "--vz-agent-purple", tw: "agent-purple", group: "agent", description: "The purple an owner can give an agent's face: the face's background, with dots in the theme's lightest or darkest color" },
  { name: "agent/magenta", cssVar: "--vz-agent-magenta", tw: "agent-magenta", group: "agent", description: "The magenta an owner can give an agent's face: the face's background, with dots in the theme's lightest or darkest color" },
];

export type SizeToken = { name: string; cssVar: string; kind: "radius" | "space" };

export const sizeTokens: SizeToken[] = [
  { name: "radius/xs", cssVar: "--vz-radius-xs", kind: "radius" },
  { name: "radius/sm", cssVar: "--vz-radius-sm", kind: "radius" },
  { name: "radius/md", cssVar: "--vz-radius-md", kind: "radius" },
  { name: "radius/lg", cssVar: "--vz-radius-lg", kind: "radius" },
  { name: "radius/xl", cssVar: "--vz-radius-xl", kind: "radius" },
  { name: "radius/2xl", cssVar: "--vz-radius-2xl", kind: "radius" },
  { name: "radius/pill", cssVar: "--vz-radius-pill", kind: "radius" },
  { name: "space/2", cssVar: "--vz-space-2", kind: "space" },
  { name: "space/4", cssVar: "--vz-space-4", kind: "space" },
  { name: "space/6", cssVar: "--vz-space-6", kind: "space" },
  { name: "space/8", cssVar: "--vz-space-8", kind: "space" },
  { name: "space/10", cssVar: "--vz-space-10", kind: "space" },
  { name: "space/12", cssVar: "--vz-space-12", kind: "space" },
  { name: "space/14", cssVar: "--vz-space-14", kind: "space" },
  { name: "space/16", cssVar: "--vz-space-16", kind: "space" },
  { name: "space/20", cssVar: "--vz-space-20", kind: "space" },
  { name: "space/24", cssVar: "--vz-space-24", kind: "space" },
  { name: "space/32", cssVar: "--vz-space-32", kind: "space" },
  { name: "space/48", cssVar: "--vz-space-48", kind: "space" },
];

export const toneModes = ["muted", "default", "faint", "inverse", "failed", "live", "retrying"] as const;
export type ToneMode = (typeof toneModes)[number];

/** The Color token each tone mode resolves to. */
export const toneAliases: Record<ToneMode, string> = {
  muted: "--vz-text-muted",
  default: "--vz-text",
  faint: "--vz-text-faint",
  inverse: "--vz-ground",
  failed: "--vz-failed",
  live: "--vz-live",
  retrying: "--vz-retrying",
};

export type TypeStyle = { name: string; utility: string; family: "sans" | "mono"; description: string };

export const typeStyles: TypeStyle[] = [
  { name: "Type/display", utility: "type-display", family: "sans", description: "Greetings and brand moments. One per screen" },
  { name: "Type/title", utility: "type-title", family: "sans", description: "Page titles" },
  { name: "Type/bar", utility: "type-bar", family: "sans", description: "A page's title in the page bar" },
  { name: "Type/heading", utility: "type-heading", family: "sans", description: "Card, panel and section headings" },
  { name: "Type/prose", utility: "type-prose", family: "sans", description: "Chat replies and long reading" },
  { name: "Type/body", utility: "type-body", family: "sans", description: "Default text, nav items" },
  { name: "Type/body-para", utility: "type-body-para", family: "sans", description: "Multi-line body text" },
  { name: "Type/body-medium", utility: "type-body-medium", family: "sans", description: "Selected nav item, emphasised body" },
  { name: "Type/body-strong", utility: "type-body-strong", family: "sans", description: "Agent and item names" },
  { name: "Type/ui", utility: "type-ui", family: "sans", description: "Controls, inputs, table cells" },
  { name: "Type/ui-para", utility: "type-ui-para", family: "sans", description: "Descriptions and captions" },
  { name: "Type/ui-medium", utility: "type-ui-medium", family: "sans", description: "Buttons, tabs, emphasised controls" },
  { name: "Type/ui-strong", utility: "type-ui-strong", family: "sans", description: "Notice titles, primary buttons" },
  { name: "Type/small", utility: "type-small", family: "sans", description: "Metadata, helper text" },
  { name: "Type/small-para", utility: "type-small-para", family: "sans", description: "Multi-line helper text" },
  { name: "Type/small-medium", utility: "type-small-medium", family: "sans", description: "Small buttons, chips" },
  { name: "Type/small-strong", utility: "type-small-strong", family: "sans", description: "Small emphasis" },
  { name: "Type/label", utility: "type-label", family: "mono", description: "Uppercase section and column labels" },
  { name: "Type/mono-xs", utility: "type-mono-xs", family: "mono", description: "Timestamps, counts, ids" },
  { name: "Type/mono-xs-medium", utility: "type-mono-xs-medium", family: "mono", description: "Keys and card numbers" },
  { name: "Type/mono-sm", utility: "type-mono-sm", family: "mono", description: "Tool arguments, model ids, meta lines" },
  { name: "Type/mono-sm-medium", utility: "type-mono-sm-medium", family: "mono", description: "Tool and function names" },
  { name: "Type/code", utility: "type-code", family: "mono", description: "Inline code, keys, values" },
  { name: "Type/code-block", utility: "type-code-block", family: "mono", description: "Code blocks and diffs" },
  { name: "Type/code-medium", utility: "type-code-medium", family: "mono", description: "Skill and file names" },
];

export const elevations = [
  { name: "Elevation/popover", utility: "shadow-popover", description: "Menus, pickers, toasts" },
  { name: "Elevation/dialog", utility: "shadow-dialog", description: "Dialogs and confirmations" },
  { name: "Elevation/lift", utility: "shadow-lift", description: "A page's buttons and the composer over the page" },
  { name: "Elevation/edge", utility: "shadow-edge", description: "A page's header while the page is scrolled under it" },
  { name: "Elevation/tuck", utility: "shadow-tuck", description: "A back panel's foot, behind the composer" },
  { name: "Elevation/chip", utility: "shadow-chip", description: "The status pills above the composer" },
  { name: "Elevation/key", utility: "shadow-key", description: "The lower edge of something that can be pressed" },
  { name: "Elevation/key-ink", utility: "shadow-key-ink", description: "The same edge under an ink fill" },
  { name: "Elevation/key-shell", utility: "shadow-key-shell", description: "The same edge for a key on the shell (the rail), light in a dark theme" },
  { name: "Elevation/well", utility: "shadow-well", description: "The shade inside something that takes a value" },
] as const;

/**
 * Motion presets for motion/react. Durations and easings mirror the CSS motion
 * tokens (--vz-duration-*, --vz-ease-* in tokens.css) — seconds there, seconds
 * here, one conceptual scale in two runtimes. Springs have no CSS analog, so
 * this is their only home.
 */
export const motionDurations = { fast: 0.12, base: 0.18, slow: 0.28 } as const;

export type MotionEase = [number, number, number, number];

export const motionEases = {
  /** The house ease: hover, press and other immediate feedback. */
  standard: [0.2, 0, 0, 1] as MotionEase,
  /** Deceleration for confident arrivals; exits run faster on the standard ease. */
  arrive: [0.16, 1, 0.3, 1] as MotionEase,
} as const;

export const motionSprings = {
  /** Switches, checkboxes, checks: a crisp settle with a breath of overshoot. */
  crisp: { type: "spring", stiffness: 600, damping: 45 },
  /** Sliding indicators (tabs, night strip): glides to rest. */
  glide: { type: "spring", stiffness: 420, damping: 36 },
} as const;
