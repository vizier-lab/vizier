# Feature Specification: Agent Profile Customization

**Feature Branch**: `076-agent-profile-customization`

**Created**: 2026-12-11

**Status**: Draft

**Input**: User description: "Let's brainstorm and mock up agent sigil/profile customization. Keep it simple: the agent's owner can pick a color from a limited list (the 8 accent colors of a base16 palette), and the color follows the current WebUI theme. They can choose between profile variants (the other boring-avatars styles), defaulting to the sigil; for a sigil the chosen color is the background and the dots are 'white' relative to the theme. They can reroll the generated sigil/profile instead of it being locked to the agent id." Refined in discussion: Plain stays as today's look and as the default for every existing agent; the styles offered are Sigil, Bauhaus, Ring and Pixel, plus the existing uploaded picture; dots take the theme's lightest color and flip to its darkest where the lightest would be hard to see; the profile applies at once and is not part of the Config form's Save, because saving rebuilds the agent and stops its running turns; a new agent starts with a random color; the agent changing its own profile is not part of this feature.

## Context

Every agent has a face. Today it is drawn from the agent's id and nothing else: an 8×8 mirrored pattern of ink dots on the page background, with the same look in every theme. The only way to change it is to upload a picture. Two agents differ only by their pattern, so a rail of agents is a column of near-identical black-and-white squares, and the pattern cannot be changed without changing the id, which cannot change after creation.

This feature lets the person who owns an agent give it a profile of its own:

| Part | What it is | Default |
|---|---|---|
| **Style** | how the face is drawn: Sigil, Bauhaus, Ring or Pixel (or an uploaded picture, as today) | Sigil |
| **Color** | one of eight accent colors, or Plain | Plain for existing agents; random for a new one |
| **Pattern** | which generated pattern the style draws | derived from the agent id, until rerolled |

A color is a *slot* (Red, Orange, Yellow, Green, Cyan, Blue, Purple, Magenta), never a fixed shade. Each color theme decides which shade a slot is, so an agent's color follows the viewer's theme and its light or dark mode.

People keep their round, generated faces; this feature is about agents only. Agents stay rounded squares in every style so the two never read alike.

This changes two screens (the New agent dialog's Identity step and the agent's Config tab) and every place an agent's face is drawn. Per the constitution those screens were mocked up and reviewed before this spec: see [`mockups/`](mockups/).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - An owner gives an agent a color and a style (Priority: P1)

An owner opens an agent's Config and, in the Identity card, picks a style and a color. The face changes in the card, in the agent rail and everywhere else it appears, straight away, and the agent is not restarted.

**Why this priority**: It is the feature. Without it nothing else is visible.

**Independent Test**: Open Config for an agent, pick Blue, then Ring. Check the card, the rail and the chat header show a blue ring face, with no "Unsaved changes" notice and no interruption of a turn that was running.

**Acceptance Scenarios**:

1. **Given** an agent with the Plain sigil, **When** the owner picks Blue, **Then** the sigil shows a blue background with light dots, in the card, the rail and in chat.
2. **Given** a Blue sigil, **When** the owner picks the Bauhaus style, **Then** the face becomes a Bauhaus drawn in tones of the same blue.
3. **Given** an agent is in the middle of a turn, **When** the owner changes its color, **Then** the turn carries on and the agent is not rebuilt.
4. **Given** the owner has also edited the Description, **When** they pick a color and press Save changes, **Then** both are saved, and the agent restarts because of the Description. If only the color was changed, the agent does not restart.
5. **Given** a color is chosen, **When** the owner picks Plain, **Then** the face goes back to ink dots on the page background.

---

### User Story 2 - An owner rerolls the pattern (Priority: P1)

An owner does not like the pattern their agent got from its id. They press Reroll and the agent gets another pattern, in the same style and color. They can press it again until they like one, or go back to the id's pattern.

**Why this priority**: It was asked for explicitly, and it is what makes two agents with the same color distinguishable.

**Independent Test**: Press Reroll three times and check each shows a different pattern; reload and check the last one stayed; press "use agent ID" and check the original pattern returns.

**Acceptance Scenarios**:

1. **Given** an agent showing the pattern from its id, **When** the owner presses Reroll, **Then** a different pattern appears everywhere the face is drawn, and the agent's id is unchanged.
2. **Given** a rerolled agent, **When** the page is reloaded or another person opens the agent, **Then** the rerolled pattern is shown.
3. **Given** a rerolled agent, **When** the owner chooses "use agent ID", **Then** the pattern derived from its id returns exactly as it was before.
4. **Given** any generated style, **When** the owner presses Reroll, **Then** that style's pattern changes, not just the sigil's.

---

### User Story 3 - A person chooses a profile while creating an agent (Priority: P1)

In the New agent dialog, the Identity step has a Profile card under Identity. The person sees the face in the Preview card as they type the name and choose a style and color. Nothing is saved until Create agent.

**Why this priority**: Creation is where a person first meets the face, and where a column of Plain faces starts.

**Independent Test**: Open New agent, type a name, pick a style and color, press Reroll, create the agent, and check the rail shows exactly the face the Preview card showed.

**Acceptance Scenarios**:

1. **Given** the dialog is opened, **Then** the Profile card shows a random color already chosen, the Sigil style, and the pattern derived from the id.
2. **Given** the person types a name and has not rerolled, **When** the Agent ID follows the name, **Then** the face in the Preview card changes with it.
3. **Given** the person has rerolled, **When** the Agent ID changes, **Then** the face no longer changes.
4. **Given** a profile is chosen, **When** the person creates the agent, **Then** the agent appears with that profile and the dialog needed no additional step.
5. **Given** the person cancels, **Then** no profile is saved and the next opening starts clean with a new random color.
6. **Given** a screen too small to show the Preview card, **Then** the Profile card shows the face itself.
7. **Given** the Review step, **Then** it states the chosen profile, for example "Green sigil".

---

### User Story 4 - Existing agents do not change (Priority: P2)

After the upgrade every agent looks exactly as before until its owner chooses otherwise, including agents with an uploaded picture.

**Why this priority**: Nobody should find their agents' faces changed by an update.

**Independent Test**: Compare each existing agent's face before and after the upgrade, at every size.

**Acceptance Scenarios**:

1. **Given** an agent that has never had a profile set, **Then** its face is the Plain sigil drawn from its id, identical to before.
2. **Given** an agent with an uploaded picture, **Then** the picture is still shown.
3. **Given** an agent with a picture, **When** the owner removes the picture, **Then** the face returns to the generated profile it had.

---

### User Story 5 - Color follows each viewer's theme (Priority: P2)

A person who switches theme, or between light and dark, sees every agent's color change to that theme's shade for the same slot, and the dots stay readable.

**Why this priority**: The color must belong to the interface, not clash with it, and this is a stated requirement.

**Independent Test**: Give an agent Yellow. Switch through the bundled themes in light and dark and check the face is that theme's yellow and its dots can be seen in each.

**Acceptance Scenarios**:

1. **Given** a Blue agent, **When** the viewer changes theme, **Then** the face shows that theme's blue without any change to the agent.
2. **Given** a theme whose lightest color is hard to see against the chosen color, **Then** the dots use the theme's darkest color instead.
3. **Given** two people with different themes looking at the same agent, **Then** each sees their own theme's shade.
4. **Given** the default theme, which has no colors of its own today, **Then** all eight slots still show.

---

### User Story 6 - The face is still readable at every size and when live (Priority: P3)

The face is recognisable in the smallest line of chat and in the largest identity card, and the "live" signal on a running agent is visible on every color.

**Why this priority**: A color that hides the live dot would make an agent look idle when it is working.

**Independent Test**: Show a live agent in every color at every size and find its live signal.

**Acceptance Scenarios**:

1. **Given** a live sigil of any color, **Then** the live signal is visible against it.
2. **Given** any style, **When** drawn at the smallest size, **Then** it is still a clear, distinct shape and not a smudge.

---

### Edge Cases

- A theme that supplies no colors of its own: the eight slots fall back to the default theme's set, so no slot is ever empty.
- A person with a keyboard only, or a screen reader: styles and colors are a labelled choice with named options, and a color is named, never conveyed by shade alone.
- A person who prefers reduced motion: the change of face has no animation.
- The agent id cannot change, so the id-derived pattern is stable for the life of the agent.
- Two agents given the same color and style: they differ by pattern; rerolling can still land two the same, which is acceptable and rare.
- Saving the profile fails (server unreachable, refused): the face goes back to what it was and the person is told, in plain words, that it was not saved.
- Two people change the same agent's profile at once: the last change wins, and the other sees it on their next load.
- An uploaded picture is chosen while a color is set: the picture shows; the color and pattern are kept and return if the picture is removed.
- A person without the right to change the agent's settings: they see the face but no controls to change it.
- Agent faces shown outside the WebUI (chat platforms, notifications that carry only an uploaded picture): unchanged; generated profiles are drawn by the WebUI only.

## Requirements *(mandatory)*

### Functional Requirements

**The profile**

- **FR-001**: An agent MUST have a profile made of a style, a color and a pattern, any of which may be unset.
- **FR-002**: The styles offered MUST be Sigil, Bauhaus, Ring and Pixel, plus the existing uploaded picture. Sigil MUST be the default.
- **FR-003**: The colors offered MUST be eight accent slots (Red, Orange, Yellow, Green, Cyan, Blue, Purple, Magenta) and Plain. An agent MUST store the slot, never a shade.
- **FR-004**: Plain MUST be exactly today's look (ink dots on the page background) and MUST be the profile of every agent that has not had one set.
  - Decided 2026-12-11: Plain is ink dots in every theme. A sigil no longer takes one of a palette theme's hues by agent ID, so an unset agent in Catppuccin or Gruvbox changes from a hued sigil to ink dots.
  - Decided 2026-12-11: the agent's own name takes the slot's raw shade wherever chat names the agent (reply head, trail line, consultation, banners, greeting, switcher). It is not fitted for text contrast, so a name matches its face. Plain agents and agents with a picture keep the text color.
- **FR-005**: Whatever the style, the face MUST be a rounded square.

**Color and theme**

- **FR-006**: A slot MUST resolve to the viewer's current theme's shade, for the viewer's current light or dark mode, at the moment it is drawn.
- **FR-007**: Every theme, including one with no colors of its own, MUST provide all eight slots.
- **FR-008**: A Sigil with a color MUST draw that color as its background and its dots in the theme's lightest color, switching to the theme's darkest color where the lightest would fall below 3:1 contrast against that color.
- **FR-009**: A style other than Sigil MUST be drawn in tones made from the one chosen color, so an agent keeps its color whatever its style.
- **FR-010**: The live signal on a running agent MUST be visible on every color.

**The pattern and Reroll**

- **FR-011**: An agent with no chosen pattern MUST show the pattern derived from its id, exactly as today.
- **FR-012**: Reroll MUST give the agent a different pattern from the one shown, keep it, and leave the id unchanged. The new pattern MUST apply to whichever generated style is chosen.
- **FR-013**: The person MUST be able to return to the pattern derived from the id.
- **FR-014**: A rerolled pattern MUST be the same for everyone who sees the agent, and on every reload.

**Where the face appears**

- **FR-015**: Everywhere the WebUI draws an agent's face (the agent rail, the switcher, chat lines and headers, home, cards, lists, previews, at every size) MUST draw the agent's profile and never only its id.

**Config**

- **FR-016**: The Identity card on Config MUST show the face with a Reroll control, the style choice and the color choice.
- **FR-017**: A change to the profile on Config is part of the page's draft, shows on the page at once, and is saved by Save changes. Saving a changed profile MUST NOT rebuild the agent or stop a running turn: a save that changes only the profile skips the restart and its confirmation. Decided 2026-12-11, replacing "applies at once, outside Save".
- **FR-018**: Choosing the picture MUST disable color and Reroll while it is chosen, and removing it MUST restore the generated profile.

**Creation**

- **FR-019**: The Identity step of New agent MUST include a Profile card with the same style, color and Reroll choices, and the Preview card MUST show the face as chosen.
- **FR-020**: A new agent MUST start with the Sigil style and a randomly chosen color.
- **FR-021**: Nothing about the profile MUST be saved until Create agent, and creating an agent with a profile MUST NOT add a step.
- **FR-022**: Where the Preview card is not shown, the Profile card MUST show the face itself.
- **FR-023**: The Review step MUST state the chosen profile.

**Access and failure**

- **FR-024**: Only a person who may change the agent's settings MAY change its profile; everyone who may see the agent sees the same profile.
- **FR-025**: If the profile cannot be saved, the face MUST return to what was saved and the person MUST be told.
- **FR-026**: The style and color choices MUST be operable by keyboard, with a name for every option, and the color MUST be named in text.

### Key Entities

- **Agent profile**: how an agent's face looks. A style, a color slot and a pattern, each optional; it belongs to the agent and is the same for everyone who sees it.
- **Style**: a way of drawing the face (Sigil, Bauhaus, Ring, Pixel), or an uploaded picture.
- **Color slot**: one of eight named accent colors or Plain; its shade comes from the viewer's theme.
- **Pattern**: which generated arrangement a style draws. By default it follows the agent id; Reroll gives it one of its own.
- **Theme**: the viewer's color scheme, in light or dark, which supplies a shade for each slot, and a lightest and darkest color for the dots.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An owner can change an agent's color from Config in two actions or fewer (choose, done) and, once they press Save changes, see it in the agent rail within one second with no restart.
- **SC-002**: After the upgrade, 100% of existing agents look exactly as they did before, at every size, until their owner changes them.
- **SC-003**: Changing any part of a profile never interrupts a running turn.
- **SC-004**: In every bundled color theme, in light and dark, the dots of a colored sigil reach at least 3:1 contrast against all eight colors.
- **SC-005**: Every Reroll shows a pattern different from the one just shown.
- **SC-006**: Choosing a profile while creating an agent adds no step to the five the dialog has today.
- **SC-007**: Eight agents given the eight different colors show eight clearly distinct faces side by side in the agent rail, in every bundled theme.
- **SC-008**: A live agent's signal can be found on every color at every size.

## Assumptions

- Only the agent's owner, and anyone who may already change its settings, can change a profile; this follows how Config is guarded today and adds no new permission.
- The agent changing its own profile (for example through a tool) is a possible later feature. It would write the same three fields, so nothing here prevents it, but it is not part of this feature.
- A new agent's random color is a starting point only; Plain is one choice away. If a different default is wanted, it is a one-line change.
- The eight shades per theme are tuned when built, so that FR-008 and SC-004 hold; the values in the mockup are placeholders taken from the published palettes.
- Agents' faces outside the WebUI (chat platforms, notifications) keep showing the uploaded picture when there is one, as today; drawing generated profiles there is out of scope.
- People's faces, the uploaded-picture cropping and the agent id rules are unchanged.
- The profile is part of the agent's identity in the same way the uploaded picture is today, and is kept and moved wherever that picture is.
- Mockups, approved before this spec: [`mockups/agent-profile-picker.html`](mockups/agent-profile-picker.html) (the picker, in context and across themes) and [`mockups/agent-profile-creation-and-config.html`](mockups/agent-profile-creation-and-config.html) (the New agent dialog's Identity step and the Config tab).
