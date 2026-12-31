# Changelog

## Unreleased (quiet chat lines)

- D26 Banner: the working tone leads with the spinner and takes `message`, `meta` and `agentId`.
- D44 AgentHeader: `note`, a fact about the turn after its time.
- ProgressBar and UploadTile: a solid bar. Removed the `segmented` utility.
- QuestionSet: ClosedQuestions is a plain line, with no box.
- Rail: `busy` on an agent, for one that is starting or fetching a model. DotGrid: `over`.
- IconButton: removed `busy`.
- Removed StoppedNote, Thinking, BackgroundReportCard, SetupItem, CommandNote, MentionNote and AgentStartingCard. The activity trail's line, DeliveryLine and Banner take their place.

## Unreleased (full emoji set)

- X78 EmojiPicker: every emoji, under category tabs, with a preview row, and it remembers what was picked. `EMOJI`, `searchEmoji` and `EmojiEntry` are no longer exported.

## Unreleased (slim composer)

- Composer: one row until there is more to write, a square Send, the plus menu, `work`, `opened`, `companion`, `spoken` and `phone`. Removed `hint`, `footTrailing`, `afterTools` and `tokenText`.
- D62 WorkPanel: what the composer opens above its text. Replaces StatusStrip and StatusPanel.
- X36 ContextRing: ContextButton, the ring as a picker's trigger, and ContextMeter.
- X41 Picker: `header`, `anchor` and `sheet`. A popup takes the focus and closes on Escape.
- X37 FilePreview: `action`, a button in words before the icons.
- VoiceRecorder: discard leads the row, and `onStop`.
- X19 DropZone: `look="cover"`, over a whole panel.
- D73 Island: one line of tools that never wraps, IslandModel with the context ring, and IslandModels, the list under the message box.
- X41 Picker: `rail.across`, the groups by name over the list.
- Composer: `opened` in a `bare` composer opens under its tools.
- X78 EmojiPicker: opens above its trigger when there is no room below, and nothing around it cuts it off.

## Unreleased (spec 088, omnisearch)

- X125 SearchDialog: the box search opens in, a full-screen sheet on a phone.
- X41 Picker: a `prefix` and `suffix` in the field, `onFieldKeyDown`, `keepSelection`, per-section `loading` and `note`, rows of different heights and `fill`. HighlightMatch takes ranges.
- Rail and MobileTopBar: `onSearch`, a search button.
- MobileTopBar: a full-width header flush with the screen, no longer a floating card. It keeps the shadow.
- Rail, ContextSidebar and SettingsNav: they start and end level, clear of where the page's corners curve.
- FilePreview: `look="fitted"`, a box the size of its file, for pictures, video, sound and files with no preview.
- `fade-under-bar`: the eased fade under a floating header.
- Rail: Home and the foot's buttons are squares, and Home, when open, is filled like them instead of carrying the marker.
- Rail: `sidebarToggle`, under the search button. Replaces SidebarToggle and PageBar's `lead`.

## Unreleased (spec 085, learning journal)

- X118 JournalEntryRow: one reflection or dream on the Learning page, the lesson as its headline. Replaces X56 DreamJournalEntry.
- Removed NightStrip (X69) with the Dreams page.

## Unreleased (spec 024, WebUI rewrite)

- Motion: a timing and easing scale (`--vz-duration-fast|base|slow`, `--vz-ease-standard|arrive`), one-shot keyframes (rise-in, fade-in, pop-in, slide-in-right, slide-down-in) and `motion/react` for the parts CSS cannot express (presence exits, shared-layout indicators, springs, height auto). `MotionProvider` honours prefers-reduced-motion.
- Dialog, Modal, SlideOver: the scrim and panel settle in, and animate out before the dialog closes.
- Menu, Picker, Select, SortSelect, EmojiPicker, DateTimeField: popovers fade and rise; the listbox and picker keep their surface while they leave.
- Toast: slides in, and the stack glides up when one is dismissed.
- Switch: the thumb springs between its ends. Checkbox and Radio: the mark pops in.
- Tab, FilterTabs, Segment: the active underline and pill glide between their options.
- ToggleSection: its settings unfold with the switch.
- Sidebar: the rail eases between its two widths.
- Banner: banners rise into place. Tooltip: a quick fade.
- StackedBarChart, BarList, ActivityGrid: bars grow from the baseline, dots arrive by row. NightStrip: the selection halo glides between nights. ContextRing: the arc sweeps on.
- Button and IconButton: a press micro-scale; every hover, press and selected state eases at house timing.

- X81 LoadMore: the end of a paged list, with a button or auto-load look.
- X41 Picker: `onEndReached`, `loading`, `search.mode` for server-paged lists.
- X78 EmojiPicker: a searchable emoji grid in a popover, with a recent row and a bundled list.
- Table: sortable columns (`onSort`, `sorted`) for the CSV preview.
- InteractivePage: `actions` slot beside full screen.
- Composer: while busy, typed text turns Stop back into Send (the message queues).
- X77 DateTimeField: a date and a time in one field, with a month grid and a time row.
- X69 NightStrip: `live`, `hint`, `selected`, `onSelectNight`.
- X56 DreamJournalEntry: a `removed` change kind and `href` on a change.
- Icons: `calendar`.
- X76 MarkdownEditor: Tiptap 3 with markdown in and out; rich, markdown and split modes (the library's only new runtime dependency).
- RevisionRow: `added`/`removed` are optional.
