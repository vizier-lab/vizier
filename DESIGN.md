---
name: Vizier
description: A quiet, monochrome workspace for living with AI agents. Color appears only when something is alive, waiting or wrong.
colors:
  # Light theme. The same key with "-dark" is its dark value.
  ground: "#ffffff"
  shell: "#f1f1f3"
  panel: "#ffffff"
  surface: "#f4f4f5"
  raised: "#e9e9ec"
  pressed: "#dcdce0"
  border: "#e4e4e7"
  border-strong: "#d4d4d8"
  border-hover: "#a1a1aa"
  focus: "#3f3f46"
  text: "#111114"
  text-soft: "#3f3f46"
  text-muted: "#5b5b66"
  text-faint: "#6e6e78"
  ink: "#111114"
  ink-hover: "#2e2e33"
  ink-pressed: "#45454d"
  select: "#e9e9ec"
  live: "#059669"
  live-text: "#046c4e"
  retrying: "#a86a12"
  retrying-bg: "#fbf4e6"
  retrying-line: "#ebd9b0"
  failed: "#c8371d"
  failed-text: "#b4321c"
  failed-bg: "#fdf1ee"
  failed-line: "#f5c9c0"
  rank-text: "#3651c4"
  rank-bg: "#e6ebfb"
  selection: "#6b6b76"
  selection-text: "#ffffff"
  # Dark theme
  ground-dark: "#0b0b0c"
  shell-dark: "#070708"
  panel-dark: "#0b0b0c"
  surface-dark: "#151518"
  raised-dark: "#1c1c20"
  pressed-dark: "#26262b"
  border-dark: "#242428"
  border-strong-dark: "#303036"
  border-hover-dark: "#45454d"
  focus-dark: "#d6d6dc"
  text-dark: "#ededef"
  text-soft-dark: "#d6d6dc"
  text-muted-dark: "#a0a0aa"
  text-faint-dark: "#8b8b96"
  ink-dark: "#f2f2f5"
  ink-hover-dark: "#d6d6dc"
  ink-pressed-dark: "#bdbdc5"
  select-dark: "#1c1c20"
  live-dark: "#10b981"
  live-text-dark: "#10b981"
  retrying-dark: "#e2b04a"
  retrying-bg-dark: "#2a2213"
  retrying-line-dark: "#4a3d22"
  failed-dark: "#e5654b"
  failed-text-dark: "#f0a394"
  failed-bg-dark: "#2a1714"
  failed-line-dark: "#4a2a26"
  rank-text-dark: "#9db1f5"
  rank-bg-dark: "#1e2540"
typography:
  display:
    fontFamily: "Schibsted Grotesk Variable, ui-sans-serif, system-ui, sans-serif"
    fontSize: "32px"
    fontWeight: 600
  title:
    fontFamily: "Schibsted Grotesk Variable, ui-sans-serif, system-ui, sans-serif"
    fontSize: "20px"
    fontWeight: 600
  bar:
    fontFamily: "Schibsted Grotesk Variable, ui-sans-serif, system-ui, sans-serif"
    fontSize: "17px"
    fontWeight: 600
  heading:
    fontFamily: "Schibsted Grotesk Variable, ui-sans-serif, system-ui, sans-serif"
    fontSize: "15px"
    fontWeight: 600
  prose:
    fontFamily: "Schibsted Grotesk Variable, ui-sans-serif, system-ui, sans-serif"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: "24px"
  body:
    fontFamily: "Schibsted Grotesk Variable, ui-sans-serif, system-ui, sans-serif"
    fontSize: "14px"
    fontWeight: 400
  ui:
    fontFamily: "Schibsted Grotesk Variable, ui-sans-serif, system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 400
  ui-medium:
    fontFamily: "Schibsted Grotesk Variable, ui-sans-serif, system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 500
  ui-strong:
    fontFamily: "Schibsted Grotesk Variable, ui-sans-serif, system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 600
  small:
    fontFamily: "Schibsted Grotesk Variable, ui-sans-serif, system-ui, sans-serif"
    fontSize: "12.5px"
    fontWeight: 400
  label:
    fontFamily: "JetBrains Mono Variable, ui-monospace, SFMono-Regular, Menlo, monospace"
    fontSize: "10.5px"
    fontWeight: 500
    letterSpacing: "0.06em"
  mono-xs:
    fontFamily: "JetBrains Mono Variable, ui-monospace, SFMono-Regular, Menlo, monospace"
    fontSize: "10.5px"
    fontWeight: 400
  mono-sm:
    fontFamily: "JetBrains Mono Variable, ui-monospace, SFMono-Regular, Menlo, monospace"
    fontSize: "11.5px"
    fontWeight: 400
  code:
    fontFamily: "JetBrains Mono Variable, ui-monospace, SFMono-Regular, Menlo, monospace"
    fontSize: "12.5px"
    fontWeight: 400
rounded:
  xs: "4px"
  sm: "6px"
  md: "8px"
  lg: "10px"
  xl: "12px"
  2xl: "16px"
  pill: "999px"
spacing:
  "2": "2px"
  "4": "4px"
  "6": "6px"
  "8": "8px"
  "10": "10px"
  "12": "12px"
  "14": "14px"
  "16": "16px"
  "20": "20px"
  "24": "24px"
  "32": "32px"
  "48": "48px"
components:
  button-primary:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.ground}"
    typography: "{typography.ui-strong}"
    rounded: "{rounded.md}"
    height: "34px"
    padding: "0 14px"
  button-primary-hover:
    backgroundColor: "{colors.ink-hover}"
  button-primary-active:
    backgroundColor: "{colors.ink-pressed}"
  button-secondary:
    backgroundColor: "{colors.panel}"
    textColor: "{colors.text}"
    typography: "{typography.ui-medium}"
    rounded: "{rounded.md}"
    height: "34px"
    padding: "0 14px"
  button-secondary-hover:
    backgroundColor: "{colors.raised}"
  button-secondary-active:
    backgroundColor: "{colors.pressed}"
  button-destructive:
    backgroundColor: "{colors.failed}"
    textColor: "{colors.ground}"
    typography: "{typography.ui-strong}"
    rounded: "{rounded.md}"
    height: "34px"
    padding: "0 14px"
  text-field:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
    height: "40px"
    padding: "0 10px 0 12px"
  search-field:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text}"
    typography: "{typography.ui}"
    rounded: "{rounded.md}"
    height: "34px"
    padding: "0 12px"
  entry-row:
    textColor: "{colors.text}"
    typography: "{typography.ui-medium}"
    rounded: "{rounded.md}"
    height: "42px"
    padding: "8px"
  entry-row-hover:
    backgroundColor: "{colors.surface}"
  entry-row-selected:
    backgroundColor: "{colors.raised}"
  nav-item:
    textColor: "{colors.text-muted}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
    height: "31px"
    padding: "0 10px"
  nav-item-active:
    backgroundColor: "{colors.select}"
    textColor: "{colors.text}"
  page-inset:
    backgroundColor: "{colors.panel}"
    rounded: "{rounded.2xl}"
  badge:
    backgroundColor: "{colors.raised}"
    textColor: "{colors.text-muted}"
    rounded: "{rounded.xs}"
    height: "16px"
    padding: "0 4px"
  user-message:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text}"
    typography: "{typography.prose}"
    rounded: "{rounded.lg}"
    padding: "10px 14px"
    width: "480px"
---

# Design System: Vizier

This file describes the WebUI as it is built: the shell, chat, the agent pages and Settings. The website (`landing/`) is not covered.

The values above are a copy. The source is [`design/src/tokens/`](design/src/tokens/tokens.css) (`tokens.css` for color, space, radius and motion, `type.css` for type and shadows), and the Storybook catalogue in `design/` is the source of truth for components. If this file and the code disagree, the code is right and this file needs fixing.

## Overview

**Creative North Star: "The Well-Kept Ledger"**

Vizier's interface behaves like a well-kept ledger: one line per thing, the name on the left, the one fact worth knowing on the right, and no ink spent on anything else. It is read many times a day by someone who already knows what they are looking for, so it earns trust by being quick to scan and by looking the same on every page.

The pages are black, white and a narrow ramp of cool grey. Agents do the talking, and color is kept for their state: green for alive, amber for waiting, red for wrong. A screen where all is well is nearly colorless, and that is the point. When color shows up, it means something.

What you read is flat, and what you operate feels physical: a key goes down when pressed, a field is a well sunk into the page, a switch slides. It is a screen and its keys, by geometry alone: no gradients, textures or imitation materials. A background someone chose for themselves is the one exception (see Backgrounds).

Structure comes from alignment, space and dotted rules. Cards are the exception, for things that really are objects: a file, a diagram, a question that needs an answer. The few controls that must always be in reach float just above the page in small lifted boxes.

The density is that of a desktop tool (13px controls, 42px rows), with a readable column and generous space around it, so a page can hold a lot without feeling full.

**Key Characteristics:**
- Monochrome by default, in light and dark alike
- One-line rows in named sections, in place of cards and tables
- One page panel inset on a darker shell, sometimes with a second beside it
- Keys to press and wells to fill, on a page that is otherwise flat
- Small floating boxes for page buttons, save bars and the message box
- Sans for words, mono for identifiers and machine facts
- Short motion that confirms a change and then stops

## Colors

A cool, nearly neutral grey ramp, with a few status colors that are used only for status. Values below are light / dark.

### Primary
- **Ink** (`ink`, #111114 / #f2f2f5): the fill of the one main action on a page, the Send button of a plain agent and a switch that is on. It inverts with the theme: near-black on white, near-white on black.

### Secondary
- **Steward Emerald** (`live`, #059669 / #10b981): something is alive, running or being typed into. Live dots, the running glyph, the text caret of a streaming reply, the edge of a focused field. Words in it use `live-text` (#046c4e / #10b981).

### Tertiary
- **Waiting Amber** (`retrying`, #a86a12 / #e2b04a): not broken, but waiting for something: a retry, an unverified account, a count of things that need the person.
- **Ember** (`failed`, #c8371d / #e5654b): failures and destructive actions. Words use `failed-text` (#b4321c / #f0a394); a notice uses `failed-bg` with a `failed-line` border.
- **Lapis** (`rank-text` on `rank-bg`, #3651c4 on #e6ebfb / #9db1f5 on #1e2540): identity and unread marks: the Owner tag, an @mention, an unread count on the rail. It is not used for buttons or links.

### Neutral
- **Selection** (`selection`, #6b6b76 in both themes, white letters): selected text only. Selecting is the person's act, so it is never emerald nor an agent's color; other themes use their accent.
- **Shell** (`shell`, #f1f1f3 / #070708): the darkest layer, behind the rail and sidebar.
- **Panel** (`panel`, #ffffff / #0b0b0c): the page itself.
- **Surface** (`surface`, #f4f4f5 / #151518): one step off the page: a hovered row, the person's own message, a search field.
- **Raised** (`raised`, #e9e9ec / #1c1c20) and **Pressed** (`pressed`, #dcdce0 / #26262b): hover and press on controls, a selected row, a neutral badge.
- **Border** (`border`, #e4e4e7 / #242428): lines inside tables and panels, the edge of a field and of the page panel. **Border strong** (#d4d4d8 / #303036) edges a control, and **border hover** (#a1a1aa / #45454d) its hover.
- **Text** (#111114 / #ededef) for names and prose, **soft** (#3f3f46 / #d6d6dc) for field labels, **muted** (#5b5b66 / #a0a0aa) for a detail beside a name, **faint** (#6e6e78 / #8b8b96) for facts, helper text and counts.

Charts, code, the memory map and agent faces have tokens of their own (`chart-*`, `code-*`, `graph-*`, `agent-*`). An agent's face and name may carry the color its owner chose; in that agent's composer so do Send, the edge and caret of the focused field, an active companion button and the light that circles the box while the agent works. The same color marks the agent at work in its own chat: the spinner and the icon of the tool in use now, the last thinking dot, its voice in a live call, the mark of your place on the prompt ruler and the companion window's focused edge. These are small marks, never a tinted surface, with two exceptions: an agent's portrait is lit by its face, and the top of its own chat has a light wash of its color. Nothing else on the page picks that color up: statuses mean the same for every agent, so running dots stay emerald, and the word "running…" beside a colored icon is grey, since not every agent color can be read that small. A plain agent keeps ink and emerald.

### Named Rules
**The Color Means State Rule.** Green, amber and red say that something is alive, waiting or wrong. A healthy fact stays faint. Never use them to decorate, to group or to make a page livelier. The one exception is the Metavizier crown beside an agent's name, which takes `live` for a capability.

**The Token Rule.** Every color is a `--vz-*` token through its utility (`bg-surface`, `text-muted`). People can install color themes, so a raw hex breaks in all of them. A new color token needs both theme values and a role in `webui/app/lib/themes/roles.ts`.

**The Both Themes Rule.** Light and dark are equal. A change is not finished until it has been looked at in both.

## Typography

**Body Font:** Schibsted Grotesk Variable (with ui-sans-serif, system-ui)
**Label/Mono Font:** JetBrains Mono Variable (with ui-monospace, Menlo)

**Character:** A plain, slightly warm grotesque does nearly all the work, at sizes close together. Weight and grey, more than size, say what matters. The mono marks what a machine would recognize: ids, paths, model names, times.

### Hierarchy
- **Display** (600, 32px): the greeting on sign-in and on Home, and first run. One per screen, and most screens have none.
- **Title** (600, 20px): the question being asked in a step of guided setup. Not a page's title, and not an agent's questions in the chat, which use Heading so they sit in the prose.
- **Bar** (600, 17px): a page's title in its top corner.
- **Heading** (600, 15px): dialogs, side panels, empty states.
- **Prose** (400, 15px / 24px): chat messages and long reading.
- **Body** (400, 14px): sidebar items and text in fields. Medium (500) for the current item, strong (600) for who sent a message.
- **UI** (13px): the size of the controls. Medium (500) for row names, field labels and outlined buttons; strong (600) for section names and filled buttons; regular with a 20px line for descriptions.
- **Small** (400, 12.5px): details, facts, helper text.
- **Label** (mono, 500, 10.5px, 0.06em, capitals): the name of a group in a sidebar, menu or picker.
- **Mono** (10.5px, 11.5px, 12.5px): times and counts; model ids and tool names; code and file names.

Use the `type-*` utilities (`type-ui-medium`, `type-small`). Tailwind's own font sizes are switched off.

### Named Rules
**The Mono Is for Machines Rule.** Mono is for identifiers, code, times and counts. A sentence, a title or a button never uses it.

**The Label Stays in Lists Rule.** Small capitals name a group in a list of choices. They never sit above a page title or a section heading as a kicker.

**The Sentence Case Rule.** Titles, buttons and section names are in sentence case.

## Layout

**The shell.** On a wide screen the rail (66px, one face per agent or app) and the sidebar (256px) sit directly on the shell. The page is a panel inset from its edge by 12px. What a page shows beside itself (a log, one item's details, an app's chat) opens as a second inset on the right, 380px by default, with a handle in the 16px gap. The page narrows for it and stays in use. Nothing slides over a page on a wide screen.

**The page.** The title is plain text in the top left corner; the page's buttons are in a small floating box at the top right. Content scrolls underneath. Together they take 56px. Nothing marks where the header ends: no plate, line or shadow. What scrolls goes out just below the title (`melt-under`), only once the page has scrolled, and the button box keeps floating. A banner (the connection, the agent's state) is not part of the header: it is a card of its own just under it, lifted once the page passes behind. The page itself fades, never a veil laid over it: over a dark picture a veil reads as smoke. The inset is a sheet with a bright upper edge just above the shell, and the mark's dots spread from its top right corner, in grey (`PageCrown`). In an agent's own conversation its color is washed over the top, very lightly; a plain agent has none, and neither has any other page. A background someone chose takes the place of both.

**The column.** Rows, sections and forms are held to one 768px column, centred (`PageFrame width="column"`). Galleries and calendars get 1024px. The page's gutter is 24px, or 16px on a phone. Every Settings page and agent page uses the same column, so moving between them shifts nothing.

**The section.** A page is a stack of sections divided by dotted rules. Each has its name and one line about it at the left (148px) and its content at the right, 32px apart, with 24px above and below. Once the section is narrower than 620px the name goes on top.

**Long lists.** A group of more than 12 rows is cut to 10 and ends with "Show all" and the true count. A list longer than 12 gets a search field. A full list has pages of 25.

**Chat.** Messages are in a 768px column and the message box is a little wider. Everything in an agent's turn starts at the left edge of its face, with no indent. Activity lines sit 8px from the text they belong to; messages are 20px apart. The header is the title alone; a second line only says where a conversation from elsewhere comes from.

**Phones.** Below 1024px the rail, the sidebar and the insets go. A header the full width of the screen, flush with its top, in the panel's own color and set off by the edge shadow, holds the menu, the agent, search and the bell, with 44px targets. The page's title becomes a plain row under it, rows put their detail on a second line, and side panels become bottom or side sheets. Nothing scrolls sideways.

**Spacing.** One Tailwind unit is 1px here, so `p-12` is 12px. Padding, margin and gap use only 2, 4, 6, 8, 10, 12, 14, 16, 20, 24, 32 and 48; `npm run lint:tokens` checks it.

### Named Rules
**The Aligned Text Rule.** Text lines up, not boxes. A row's hover reaches 8px past the column so its words stay in line with the text around it.

**The Dotted Rule.** Dots say that one section, one group of a menu or one stretch of a chat ends and the next begins. They never go between rows, around a box or after the last section. Upright, down the left of a quote, they say the words are quoted. A dashed line is something else (see Shapes), and tables, charts and panel edges keep solid lines.

**The Lesson Exception.** An entry of the learning journal is not cut to one line: what was learned is its name, so it takes up to two, and all of it once opened.

**The No Card Stack Rule.** A page is sections and rows on the panel. Don't wrap each section in a card, and never put a card inside a card.

## Elevation & Depth

Depth is mostly tone: the shell is darkest, the page is a step above it, and a hovered row one step off the page. Shadows are for what truly floats. There are three kinds of floating thing.

**Lifted** (`surface-lifted` + `shadow-lift`) is for controls that stay above the page while it scrolls: the page's button box, save bars, the message box. It is opaque, with no visible border.

**Edge** (`shadow-edge`) is the phone's header, all the time. It is quieter than lifted. On a wide screen the header has none.

**Floating** (`surface-float` + a strong border + `shadow-popover` or `shadow-dialog`) is for what opens and closes: menus, pickers, dialogs. It is solid, a step above the page, with no blur. The exceptions are an agent's portrait, which is glass (the page shows through it, blurred), and what is laid over a picture: see Picture light.

**Delivered** (`surface-lifted` + a strong border + `shadow-lift`, 12px corners) is a file that comes with a message, the person's or the agent's (`Delivery`), or an audio message. It must never read as the small file cards of work in progress or of Artifacts: those are pressed to open, so they are keys. A file waiting in the message box is flat, since it can only be removed. One file shows as itself (a document beside its first page, a picture filling the card, a video or a recording playing in place, an unknown type as its extension); two or more pictures share one grid; anything else is one bundle with a row per file. Every delivery ends in the same footer: name, type and size, download.

### Picture light
What shows a picture is made like an agent's portrait, and only that: the picture melts into the card's glass where the words begin, its own blurred colors light them (`PictureLight`), the mark's dots spread from the far corner, and the glass has a bright edge. No line parts the picture from its name. It is for a picture that comes with a message, its card in a strip or in the Artifacts gallery, its preview on hover and at full size, and the agent's browser, where the page melts into the address above it, except while the person drives it. Menus, toasts, the message box, documents and recordings stay plain.

- **The color comes from what is shown, never from elsewhere.** A sandboxed page can't be read from outside, so its bar has the dots and no color.
- **Pictures, the browser and sandboxed pages share one frame:** glass, 12px corners. The browser's and a page's bar is 44px.
- **Words over a picture** (what the agent is doing in its browser, what it needs from you) are on `surface-veil`, which blurs and dims the picture enough to be read on any of them.
- **A picture that is not there yet** is a `DotField`: dots lighting in a ripple from the middle. They are grey while something loads. Only while an agent draws a picture do they take its color, over a still glow; the picture then shows through the same dots, which grow until they join.
- **The full preview shows the picture whole.** Nothing of it fades: its lower edge is reflected in the bar instead, and its light fills the sides a narrow picture leaves. A recording's bar has only the dots.
- **Resting on a picture's card** shows it whole (`PicturePreviews`), over a card in a row and beside one in a gallery, never larger than it is. So does a picture handed over that is cropped, and one waiting in the message box.

### Keys and wells
Two small depths belong to controls, not to things that float.

**Key** (`key` + `shadow-key`, or `shadow-key-ink` under an ink fill) is something to press: its face with a 1px lower edge. Held down, it moves 1px and the edge goes. One that stays chosen (a pad, a chip, a muted mic) stays down, as a well.

**Well** (`well` + `shadow-well`) is something that takes a value: fields, selects, search, an empty checkbox, the slot under a segmented control or a switch. It is a little darker than whatever it is on. On the frame (the rail) it is `well-shell`, which is shallower in a dark theme, where the frame is already dark: the theme's color must still show in it.

Both are worked out from the ground they stand on, so installed themes get them with no colors of their own.

### Shadow Vocabulary
- **Lift** (light `0 1px 3px rgb(0 0 0 / 0.08), 0 8px 24px -6px rgb(0 0 0 / 0.16)`; dark `0 10px 28px -4px rgb(0 0 0 / 0.7)`): lifted controls.
- **Edge** (light `0 1px 2px rgb(0 0 0 / 0.05), 0 6px 16px -4px rgb(0 0 0 / 0.09)`; dark a 1px line in the border color and `0 8px 20px -4px rgb(0 0 0 / 0.6)`): the phone's header.
- **Popover** (`0 12px 32px -8px rgb(0 0 0 / 0.5)`): menus, pickers, toasts.
- **Dialog** (`0 20px 48px -12px rgb(0 0 0 / 0.55)`): dialogs, over a 60% scrim of the ground color.
- **Tuck** (`inset 0 -16px 16px -16px rgb(0 0 0 / 0.3)`): the foot of a panel that goes behind the message box.

### Named Rules
**The Earned Shadow Rule.** A shadow means "this is above the page". Rows, sections and cards never have one; the exceptions are what the agent delivers, and file cards, which are keys.

**The Edge Means Press Rule.** A lower edge says "you can press this". Never give one to something that can't be pressed, or to a row, a link or a ghost button, which stay flat. There are two exceptions: a key hint (`Kbd`), since it draws a real key, and a link in a reply that opens something in Vizier (`EntityKey`), so it isn't taken for a website.

**The Small Box Rule.** A floating box is as wide as the buttons in it. Full-width bars, and ruled headers or footers across a page, are not used; the phone's header is the one full-width bar, and it has no rule either. A single button on its own, such as the bell, gets no box. An app is the exception: it draws its own screen to the edges, so nothing may float over it. Its buttons sit in a quiet 40px row above it, in the panel's color, with the name in muted type and no rule.

## Shapes

Corners are gently rounded and grow with the thing they belong to: 4px for tags, 6px for small buttons and segments, 8px for buttons, fields and rows, 10px for menus, messages and files, 12px for dialogs and lifted boxes, 16px for the page panel. Full pills are for dots, switches and counts.

Lines are 1px hairlines. A dashed line means a place to add something or something not settled yet: an empty slot, a queued message. Icons are Lucide outlines with a 1.7 stroke, at 13 to 17px, called by Vizier's own names (`memory`, `dreams`, `send`).

The recurring figure is the dot. The mark, the board of dots on the sign-in screens, an agent's 8×8 sigil and the state dots are all drawn from it.

## Components

Components come from `@vizier/design`; the pages' shared parts are in `webui/app/screens/shared/Entries.tsx`. They are restrained and exact: thin edges, small type, and a clear answer to hover, press and focus.

### Buttons
- **Shape:** 34px high with 8px corners. Small is 28px with 6px corners; large is 48px, for sign-in.
- **Primary:** ink fill with the ground color for text, weight 600. One per view.
- **Secondary:** the default. A key with a strong border, weight 500.
- **Ghost:** no edge until hovered, muted text. For icons, toolbars and rows, never for a word in a page header or a form footer, where it reads as a label.
- **Danger:** ember text with an ember edge, where a delete is offered: never as plain red text. On a page about one thing it is the last section, named Delete, with a line on what goes with it (`DeleteSection`); in an open row, a form or a side panel it is only the small key (`DeleteButton`); in a "…" menu it stays a menu item. **Destructive:** ember fill, for the button that confirms it.
- **States:** hover and press step through the greys in 120ms, and a key goes down 1px. Ghost and dashed buttons, which have no edge, shrink slightly (scale 0.97). Focus is a 2px ring at a 2px offset. Disabled is 40% opacity. Loading swaps the icon for the braille spinner (`Braille`), the same one the chat shows while an agent works, and the label for what is happening ("Saving…").

### Entry rows
The signature of the system, used on every list. From left to right:
- an optional mark (a logo, a file type, a face)
- the **name** (13px, 500, or mono if it is an identifier)
- a **detail** in muted 12.5px, cut short if there is no room
- one **fact** at the right in faint 12.5px; amber or ember only if it is a problem
- at most one control: a switch, a "…" menu or a small button

Rows are 42px high with no lines between them, and the hover fill shows their extent. A row goes somewhere, or opens in place with a chevron, or does nothing. Something switched off has a faint name.

### Inputs / Fields
- **Style:** 40px high, 8px corners, a well with a thin border. A code or Markdown editor stays an outlined page: a well that large reads as a hole. The label is above (13px, 500, soft) and one line of help below (12.5px, faint).
- **Focus:** the border turns emerald, or the agent's color in its composer. Text fields have no ring.
- **Message box:** Markdown takes its style as it is typed: bold, italics, code, headings, lists, quotes and fenced blocks. The marks stay in sight in faint, since the text is sent as it stands.
- **Error / Disabled:** an ember border, with the help line saying what is wrong in ember. Read-only and disabled fields are outlined and not sunk.
- **Search:** 34px high, the same well, with a count at its right end.
- **On and off:** a **switch** is a small slide in a slot, for a single setting. A **tick list** (`AbilityRow`, `Checkbox`) is for choices that need a note, a cost or settings, such as guided agent creation and permissions. A **chip** (`ToggleChip`) is a key that stays down with its light on, only for several short choices side by side with nothing to explain.
- **Picking one of a set** (an icon, a face style, a color) is a grid of pads, the chosen one held down.
- **Switch or save:** a switch applies at once. Anything typed waits for Save, except on a form where switches are part of what is being saved, such as a role.

### Save bar
A lifted box at the bottom right of the form. It appears when something has changed, says in one sentence what saving will do ("Applies to everyone who holds it, on their next request."), and offers Discard and Save. On a phone it takes the full width.

### Navigation
- **Sidebar:** 31px rows, 14px, muted, an icon before each. The current one has the `select` fill, full text color and weight 500. Groups have a mono label.
- **The agent's column:** the agent header — its face, name and state on two lines, opening the agent's menu. It is a row, not a card: no edge at rest, a `surface` fill on hover, `raised` while its menu is open. **Activity** (Artifacts, Schedule, Triggers); the sessions, which take the rest of the height, the ones the person pinned first under a Pinned label with a small pin; and at the foot Connections and Usage with today's spend. Groups are parted by space alone: the column has no lines. A row's hover buttons take room from its title, never draw over it. Everything else is in the header's menu: Capabilities (Memory, Skills, Functions, Learning) and Agent (Secrets, Export, Config).
- **An app's sidebar:** the same rows and column as an agent's, filled from what the app says it holds, never drawn by the app. Its top is the app's picture, name and version line, and opens the app's menu; shut or absent, the menu is the header's "⋯". A quiet fact is muted, a count that needs attention is a badge. It gives way before the page and the chat do.
- **The rail:** each agent, app and closed folder is a key (`shadow-key-shell`). Its face is white, or black in a dark theme, where a light lower edge shows the key instead of a lighter face. The open one stays down as a well, with a bar at its left; a face with a fill of its own (a picture, a color) gets smaller there, so the well shows around it. An open folder is a well with its keys in it. Home and the foot's icons are flat, and a well with the same bar when they are where you are. A draft app, an agent being made and the plus are dashed and flat.
- **An agent's portrait** (`AgentPortrait`) is who it is, as a card to look at: 240 by 336px, a trading card's 5:7, whatever it says. The face fills the top from edge to edge and melts into the glass at its foot; below it sit its name in its color (with a live-colored crown beside it when it has Metavizier, the one mark that takes a status color for a capability), one mono line with its id and `@owner`, at most two lines on what it is for, its capabilities as a row of muted icons (memory, skills and schedule always; web, documents, voice, drawing, learning, dreams, reading pictures, commands and own connections as switched on; all twelve stay on one row, tightening the gap at eleven and stepping down to 13px at twelve), and its model in mono. The rest of the card is glass (`surface-glass`), lit by the face's own colors blurred behind the words, with the mark's dots fading into one corner. The name is in the agent's color exactly as everywhere else; the light is held back under the words so it can be read. It shows beside any face or name of an agent the person can see, wherever that is, once the pointer rests there for 0.4s (0.2s on the rail, where agents have no tooltip), and it stands in the New agent dialog's Guided steps (scaled to 75% above them on a phone), in Config and Custom's Who it is, and at the head of the phone's Agent details, where touch has no hover. `Sigil` and `AgentName` bring the hover portrait by themselves; a name written as plain text gets `data-agent`, and a place where a face is being chosen `data-no-portrait`. The next face swaps it at once. The companion window has none, since nothing floats there. It says nothing about state, which the rail's dot does. It is only read, with nothing to press, so it has no close: leaving, a press, a scroll or Escape puts it away. Touch gets none on hover.
- **A person's portrait** (`PersonPortrait`) is the same card with a person in it: face, name, `@username · role`, at most four lines of bio, then the agents you share (four faces and the count; no row at none). The name keeps the text color, which is how it differs from an agent's.
- **The rail's foot:** search, collapse (only beside an agent's column), theme, Settings, then the person's avatar, a rounded square. It opens a small menu with who is signed in, Your profile, Change your avatar and Sign out; nothing signs out in one press. The rail and the column beside it start and stop where the page's corners end their curve, 32px from the top and the bottom.
- **A page that takes a few steps** (Export, Import agent) shows them as the same tabs, under the title. A step that can't be opened yet is disabled, not hidden. Continue and Back sit in the page's foot with a line on where things stand, and the last step sums the others up in rows that lead back to them.
- **A group of things to pick** is rows with a switch each. Past 12 it is one row with its count, which opens the whole group: searched, paged, with one button for all or all found.
- **Connections** is one page: Channels, Addons and MCP are its tabs, a segmented control under the title, and the box at the top right holds the open tab's buttons. A connected channel leads to a page of its own with two tabs, Settings first and Conversations second: pinned ones on top, then 25 at a time, with a search and, for Discord, a server to narrow to. The conversation picker in a chat's header lists WebUI chats only.
- **Back:** a page inside another has a chevron before its title. There are no breadcrumbs on agent or Settings pages.
- **Filters:** a short choice is a segmented control: one raised key in a well, which slides to the chosen option. Tabs look the same. Longer ones are a labelled select beside the search field.

### Menus, dialogs and panels
In a short dropdown the chosen row has a dot. A picker whose rows show a state of their own keeps a tick, so the two aren't confused.

Every one has a visible way to close it, closes on Escape, and closes on a press outside. The side inset is the exception to the last: it covers nothing, so it has only the × and Escape. A dialog is for a decision or a short form. Use the page itself, or a row that opens, before reaching for one.

A file's preview is as big as the file. A picture, a video, a recording or a file with no preview gets a box its own size, never enlarged; a document takes the window.

In that box the file comes first, to the edges, with its name and buttons in the bar under it and the files beside it in a strip. The arrows are beside the box, never on the picture. On a phone the box is a sheet at the foot of the screen, and the strip does without arrows. A picture larger than its box can be pressed to see it at its own size, and shows from its small copy, blurred, until it has loaded.

### Cards / Containers
Only for real objects: files in a gallery, a diagram, a notice, an agent's question.
- **Corner Style:** 10px, or 12px for a larger card
- **Background:** surface or panel
- **Border:** 1px `border`, stronger on hover if it can be pressed
- **Shadow Strategy:** none
- **Internal Padding:** 12 to 24px

### Badges and status
A badge is a 16px mono tag for a kind or a role. State is a 7px dot with a word beside it. Both the shape of the dot and the word carry the meaning, so it never rests on color alone. In a project, where many states stand side by side and a list has no room for the words, state is an icon instead, always with its words on hover and for a screen reader: a raised hand needs the person, the braille spinner works, a ticked circle is proven, a crossed one is not true now, a plain or dashed one has not begun, a pencil is not saved. What asks for an answer has the icon of what it asks: a shield for a permission, a speech bubble for a question, sliders for the settings. A list leaves out what has not begun.

Progress towards an end (a download, an upload) is a solid bar with round ends that fills in emerald, as a share of a whole (usage bars, the context ring) does in its own color. With no known size, a short piece runs along it. A code to copy by eye has one well per character. Sound is drawn on a small dot-matrix display in a well, five dots high, the same in a call, a recording and an audio message; it shows the recording's own sound, or one still row of dots when that has not been read, never a made-up shape; its play, stop and speed are keys. Play is a square key, on a video too. Figures side by side (`StatGroup`) each sit in a well, in mono. While text loads, rows of dots hold its place.

### Chat
- **The person's message** sits at the right in a flat surface bubble up to 480px wide, with a hairline edge and one square corner, under their face (top left for someone else in a Workspace). It has no lower edge: it is read, not pressed. Files sit under the bubble as the same cards as in the agent's reply, and a voice message as its player; a message with no words has no bubble. The **agent's reply** is plain prose on the page, under its face and name.
- **A message the agent has not read** has a dashed outline, with the same square corner. Where a sent message has its time, one that can join the turn has Send now, in the same small muted type and with no edge until hovered. Pressed, that becomes "Sending…". One that can only wait says nothing more.
- **The prompt ruler** is a small drum of marks at the right of the chat: the whole conversation in at most 13, with your place in the agent's color. Resting on it opens a card with that turn as the chat draws it, only smaller (the bubble, the face and name, the start of the reply) under one mono line with its number and time. The wheel rolls it prompt by prompt; a click goes there. The magnifier above the marks appears with the card and finds a prompt by its words. Lists in it end plainly: no faded edges.
- **An agent's questions** are a card: a 15px title, each question's prompt at 14px medium with its help under it, choices as full-width rows that fill when chosen (Yes/No is a pair of them), and Submit, a plain Dismiss and a faint count of what is left. Once answered it becomes a short record, each question muted beside its answer; dismissed or withdrawn, one quiet line. A value that must stay secret is asked in a dialog that says who asks and why, and that it goes to that run only.
- **What a reply is written in** (`Prose`) is mostly type, with depth in three places only. What opens something in Vizier (a memory, an artifact, a task, a skill, a function) is a small key with its icon, and so is Copy. Code is sunken like a display, and a diff tints whole lines. A callout (`> [!WARNING]`) has a lamp; only a warning and a caution have a status color. Everything else is flat: web links are underlined, a task's box is a plain tick because it can't be pressed, a table has a frame with its figures in mono, a quote has dots down its side, and a divider is the dotted rule.
- **Color in a reply** comes from the theme: the accent for links, list marks and the wash behind inline code, and the palette hues for the highlight (`hue-4`) and each kind of key. Vizier's own hues are greys, so it stays monochrome there.
- **Activity** (tools, memory, scripts) is one muted line that opens into its steps, saying what was done in plain words. While it runs, a band of light passes over the words; when it is done it is still. What else happened in a turn is as quiet, with no box and no mark: an agent that was stopped says so on that same line, in grey, because stopping is a choice and red is for failures; questions nobody answered are their icon, their title and "dismissed" or "withdrawn". A fact about the whole turn ("resumed after a restart") follows the time beside the agent's name.
- **An agent getting ready** (starting, or fetching a model) says so in one thin banner over its own chat: the spinner in its color, what it is doing, the size, the time left and the share, over a progress bar. It can't be dismissed and goes when the work ends. On the rail the agent's face dims under flickering dots, and still opens. Notifications are for what has happened, so progress is never among them.
- **The message box** is the largest lifted box, with the text on top and the tools in a row under it, at every width. The row holds, from the left, a plus (files, voice), the running work, the companion button (live-colored while the chat is in the island) and the remote mode button (live-colored while other devices can use this computer); at the right, the context ring with the model's name and the thinking level in force beside it, which opens the model picker, and a square Send, a little apart from the rest. Files waiting to go sit in one row above the text, inside the box: tiles of one size (`UploadTile`) in a row that scrolls sideways and never wraps. While they are sent, each tile fills a thin emerald bar with what has really gone and says "Saving…" until the server has it; the line beside the plus says how much is left and has Cancel. When one fails, the message stays in the box, the failed tile says why in red and Send tries only that file again. Nothing sits above or under the box, but for the host line. A live voice call is a row inside the box, over the text: the recorder's dot (red and pulsing while the microphone is open, grey while it is not), the waveform, the time, then a mic button, a speaker button (absent for an agent with no voice) and Stop. Mic, speaker and Stop are keys. One that is off is held down with a struck icon; a muted call's waveform is a still row. Being muted has no warning color: it is a choice, not a fault.
- **An empty chat** greets under the agent's face and offers nothing else: its skills are a `/` away in the message box.
- **Days** are told apart by a centred faint mono label (Today, Yesterday, Mon 14 Dec) without dots, which mark a checkpoint or work nobody typed. A chat that only holds today has none.
- **Work nobody typed** (a woken turn, an app's schedule) starts with a dotted divider carrying the agent's sigil, "Worked on this" or the schedule, the time and a chevron. It is closed by default and opens into the instruction, like a checkpoint into its handover.
- **What a message is about** (words from a reply, or a file) is a chip above the text in the box, and one muted line at the top of the message once sent: the reply arrow and the quoted words, or the file's icon and name. The line leads to where it was said, or opens the file. Reply is offered on a reply's own row, on every file card and in the file preview, and beside words that are selected. A chip alone is not a message, so Send waits for text.
- **Remote mode** is a panel over the box, 310px wide and at its left edge, where the button is: what other devices can use here, what stays at this computer (faint), what ends it, and one button. It opens on every press, so nothing turns on or off by accident. A conversation lent this way carries the same icon, live-colored, in the sidebar.
- **The host line** is one muted 13px line directly above the box on the person's other devices: the remote icon and "Remote session of" the computer. The icon is live-colored, or amber when that computer is offline, and the words say so too.
- **A request only another device can answer** (a sign-in in a browser that runs elsewhere) names that device and offers only to skip it. It never shows a button that can't work here.
- **Files are dropped anywhere on the panel**, not on the box: the whole inset becomes a field of dots that light up around the pointer, and says "Drop to attach" and what can be. An agent's file dropped there on its own is imported instead, which only its name at the drop can tell. A page without a message box only imports, and so does the rail wherever you are: its dots light too, and Import is where the file goes.
- **Making and bringing in are two tiles.** The rail's plus makes something new; the dashed tile after it, Import, brings in a file, an agent's or an app's, told apart by what is in it rather than by its name. The arrow says the direction everywhere: into Vizier points down (import), out of it points up (export). Saving an ordinary file keeps the down arrow.
- **An agent's file is a card** (`AgentFileCard`), the size of its portrait. What is held can't be read before it is let go of, so beside the pointer it is only the card's back: the mark on a field of dots, with what letting go does on it. Dropped, it goes to its place beside the steps of the import; rings run out from the mark while it is read, and the agent's portrait comes through those dots, the mark's first, until they join. When no agent came out of it, the mark goes dark. A phone shows no card.
- **The model picker** holds, from the top: how full the context is (the percentage first), search, the provider logos as a rail beside one-line model rows, and thinking effort as its foot, a thin slider with a dot per level. The model in use is the first row of its provider. The agent's own model says "Agent default". It stays open after a choice, so the effort of that model can be set, and one Reset undoes both.
- **Running work** is one count in that row, led by the activity spinner, or by a still ring while something waits. It opens inside the box, which grows upward over the messages; a side question opens the same way.
- **The `/` and `[[` lists** open there too, as plain rows with the highlighted one in `pressed`, taking the place of whatever is open until the command is typed. In the companion island they open under the text.
- **On a phone** the box always has its two rows, so the model's name fits. What the box opens (running work, the model picker) is a sheet from the bottom, as every other list is. There the model picker puts the context on its title line, the providers as a named strip across the top, and thinking effort as a button per level.

### The companion island
A window of its own over other programs (`Island`), so it is the composer's box and nothing around it: 540px wide, `lifted`, the agent's face and name in the first line, the composer without its own box at the foot. It keeps that shape while the agent works: what the person said (steering too, dashed until the agent has read it), the chat's own activity trail, and Stop in Send's place. While the agent has the mouse and keyboard, a line with an amber dot under the trail says how to take them back.
- **Choosing comes first.** With nothing shared there is no message box, only the windows to choose from and a button that says what will be shared.
- **The first line is where you are, the last is what you ask with.** Agent, conversation, New chat and Open in chat above; what is shared and the model beside the message box's own tools, in one line that never wraps: the names shorten and Send stays at the right. The agent, the conversation and the model can't be changed while the agent works.
- **Nothing floats.** The window is as large as the box, so menus and choices open inside it and it grows; labels of icon buttons are the system's own tooltips.
- **One thing at a time.** A question, a list of agents or conversations, the windows to choose from or a missing permission takes the composer's place. The models open under the message box instead, so what is being written stays in sight: search, the providers by name in a line, the rows, and thinking effort at the foot. "Waiting for you" is an amber dot at the end of the first line.
- **Off is a state, not a dead end.** While Companion is off the island opens and says so, with Turn on, and the way to its settings.
- **Close is ×, once.** It goes back from an open list; otherwise it ends companion mode, or hides the island while the agent works.

### Signing in
Every screen before the app (sign in, the first account, the desktop app's first run and its servers, confirming a chat account) stands on one page: the inset, alone on the shell, filled by a board of dots (`AuthFrame`, `DotBoard`).
- **The mark is part of the board**, drawn on the same grid, with a 360px column under it: a centred question, then the form. The field thins out behind anything written. There is no second panel and nothing to sell: whoever is here already has Vizier.
- **The green dot is the server.** In the mark and in the wordmark it is lit and breathes only while the server answers, the same fact the line at the foot words. Otherwise it is a dot like the rest.
- **Dots light around the pointer, and rings run out from the mark** while an answer is awaited. On a first visit, and only then, the mark grows out of the field and its green dot lights last.
- **The mark keeps its place from step to step.** Only what is under it changes. When that would not fit, the mark gets smaller, never the form.
- **Back is a key beside the main button**, which gets the rest of the width.
- The GitHub mark at the top right is the one link out, in muted grey. It comes last for the keyboard.

### Home
Home is a chat not yet started. Centred: a greeting, a row of agent faces that chooses who the message goes to, and under them what waits, as at most three quiet lines (two on a phone): the agent, the matter and what pressing it does. A face with something waiting has an amber dot, a failed one a red dot. The message box is at the foot, with the padding and width it has in a chat, so it does not move between the two. A phone adds New and Import as tiles after the faces. It carries no headline about what waits, no lists of chats, charts or totals.

### Backgrounds
A person can put a picture or one of the built-in scenes behind Home and their chats (`Backdrop`). There is none until they choose one, and words come first on every one of them.
- **Only the page panel has it.** The rail, the sidebar and the shell stay plain, and so does every page that isn't Home or a chat.
- **It takes the theme's brightness.** A picture keeps its colors but its light and dark are fitted to the theme; in dots it is drawn in the theme's greys. Scenes are drawn from theme tokens, so they are grey in Vizier. Aurora alone brings hues.
- **Shade, not boxes.** Words get no card behind them. In a conversation the page's own color covers the reading column and eases away to the sides; a new chat has a lighter oval; Home has none, its dots only get finer behind the words. The page fades to its own color under the message box, and an oval of it lies behind the prompt ruler, whose marks are brighter there. These, the light and sheen on an agent's portrait, the picture light, the top of a page and the light of the sign-in board's live dot are the only gradients in the interface.
- **Small grey words go up a step** over a background, and every word keeps 4.5:1.
- **Movement is the person's choice.** It is slow, has a switch, and stops when Vizier is out of sight or the device asks for less motion.

### Empty and failed states
An empty page says what would be there and gives the button that starts it, centred and with no box. A search that finds nothing says so and suggests another word. A failure says what happened, what was kept and what to do next.

### Motion
- **Fast** (120ms) for hover, press and small changes; **base** (180ms) for state changes; **slow** (280ms) for dialogs, panels and layout.
- **Standard** easing is `cubic-bezier(0.2, 0, 0, 1)`; things that arrive use `cubic-bezier(0.16, 1, 0.3, 1)`.
- New chat messages come into focus: they fade in while a 6px blur clears, without moving. History appears at once.
- A message sent from the box on the page travels from its words there to its place (slow, arriving), and gains its bubble on the way. Files that come with a message are set down just after its words, from 6px above.
- An agent at work: the dots of its face light in a ripple from the middle (the rail, its turn in the chat, Home, the companion). A pattern or a picture stays still. While an agent is made its tile flickers as an 8×8 grid of dots (`DotGrid`); then its face shows through the dots, which grow until they join (`SigilArrival`), whatever kind of face it is.
- Loading with room for it is the same grid, rippling, from 22px. Beside words that say what is happening it is the braille spinner (`Braille`). Three dots (`DotLoader`) stand alone where a file, a recording or a list has not loaded.
- Only running work loops, a live dot on the sign-in screens, and a background the person chose. With reduced motion the change still happens, without the movement.

## Do's and Don'ts

### Do:
- **Do** build a list from `EntryList` and `EntryRow`, and a page from `PageFrame` and `Section`.
- **Do** give each row one fact. Put the rest where the row opens or leads.
- **Do** show the true count when a list is cut.
- **Do** keep a healthy state quiet and a problem in plain words: what is wrong, and what to do.
- **Do** give every word button in a header or form footer an outline or a fill.
- **Do** write buttons as what will happen ("Create key", "Delete linus").
- **Do** check both themes, a phone at 390px, an empty list and a very long one.
- **Do** draw a mockup first for a new screen or component, then build it in `design/` with a story, then use it in `webui/`.

### Don't:
- **Don't** use color for decoration, or a colored badge where a faint word would do.
- **Don't** wrap sections in cards or turn a list into a table. A table is for figures compared down a column.
- **Don't** open a side panel over the page on a wide screen.
- **Don't** put a full-width bar or a ruled header or footer across a page.
- **Don't** write raw colors, font sizes or durations, or spacing off the scale.
- **Don't** stack several controls on a row. Use the "…" menu.
- **Don't** let a popup trap someone: the ×, Escape and a press outside all work.
- **Don't** add movement to something that isn't happening.
