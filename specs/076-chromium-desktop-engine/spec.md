# Feature Specification: Chromium Desktop Engine

**Feature Branch**: `076-chromium-desktop-engine`

**Created**: 2026-12-09

**Status**: Draft

**Input**: User description: "currently we use tauri 2.0 with webkit engine, this cause several issue related to uniformity of design and feature like in app browser, have limited capabilities and performance, i want to update to tauri + chromium engine"

Clarified on 2026-12-09: use Tauri's Chromium runtime (https://v3.tauri.app/develop/cef/). Chromium ships inside the app on every desktop platform, Windows included.

## Context

The desktop app draws its interface, and every page the agent's browser opens (spec 075), with the operating system's web engine: WebKit on macOS and Linux, WebView2 on Windows. As a result, screens render differently per platform, several browser features work on only one platform (075 `research.md` R16), and the app is held back by the oldest system engine it supports.

This feature moves the desktop app to one bundled Chromium, the same version on macOS, Linux and Windows, for both the interface and the agent's browser. The server edition and the WebUI opened in a person's own browser are unchanged.

Switching the engine is the easy part. **The harder part is rebuilding the agent's browser on Chromium's own automation protocol (DevTools Protocol).** Spec 075 deliberately avoided that protocol because each platform had a different engine, so today the browser works around it:

| Today (075) | Why it is a workaround |
|---|---|
| A driver script injected into each page reads it, clicks and types | Clicks and keys are synthetic page events, which some sites ignore or reject. Pages that block scripts, use closed shadow roots or cross-origin frames are partly invisible. Waiting for a page to settle is guessed in the script |
| Page pictures come from three per-platform shims | Three code paths that behave differently |
| **The live card under the trail is a screenshot taken every 150 ms** | Choppy while the agent drives. It costs a full capture per frame even when nothing changed. It cannot show what the window shows (075 `research.md` R16) |
| Mute uses each platform's own control (a private one on macOS) | Uneven, and fragile across OS updates |

With one engine everywhere, the browser drives pages through the protocol directly. The **live card becomes a real stream of the page that Chromium pushes as it paints**, not repeated screenshots.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The app looks and behaves the same everywhere (Priority: P1)

On macOS, Linux and Windows, every screen looks and behaves the same, and matches Storybook in Chrome.

**Why this priority**: Uniformity is the main reason for the change.

**Independent Test**: Open the same reference screens on all three platforms in both themes and compare them.

**Acceptance Scenarios**:

1. **Given** the new app on each platform, **When** I open the same screen at the same size and theme, **Then** the screens match apart from the window frame and font smoothing.
2. **Given** a WebKit-only workaround in the WebUI or design library, **When** the new engine ships, **Then** the workaround is gone and the feature works as it does in Chrome.

---

### User Story 2 - The card shows the page live, not a slideshow (Priority: P1)

While the agent browses, the card under the trail shows the page as smoothly as the window would: typing appears letter by letter, and scrolling and animations move. When nothing changes on the page, the card sends nothing.

**Why this priority**: The card is what the person sees of the browser. The screenshot workaround is its most visible flaw.

**Independent Test**: Have the agent type into a field and scroll a long page on a test site. Compare the card side by side with the window, and record how often the card updates while the page is still.

**Acceptance Scenarios**:

1. **Given** the agent typing or scrolling, **When** the card is on screen, **Then** each change shows in the card within a fraction of a second, without visible stutter.
2. **Given** a page that is not changing, **When** the card is on screen, **Then** no new frames are produced.
3. **Given** the card scrolled out of view or the conversation closed, **When** the agent keeps browsing, **Then** the stream stops, and it resumes when the card is visible again.
4. **Given** the agent's last action (a click, typing), **When** it happens, **Then** the card still marks it on the page, as in 075.

---

### User Story 3 - The agent drives pages the way a person would (Priority: P1)

The agent's clicks, typing and scrolling reach the page as real input, so sites that ignore scripted events work. The agent can read and act inside frames and shadow DOM. It also waits for a page to actually finish loading instead of guessing.

**Why this priority**: This is the capability gap behind "limited capabilities". It is also the bulk of the work.

**Independent Test**: Run spec 075's browser acceptance scenarios, plus a test page that accepts only trusted input, a form inside a cross-origin frame, a closed shadow root and a page that loads its content late, on all three platforms with dummyplug.

**Acceptance Scenarios**:

1. **Given** a page that ignores synthetic events, **When** the agent clicks or types, **Then** the page responds as it would to a person.
2. **Given** a field inside a cross-origin frame or a shadow root, **When** the agent reads the page, **Then** the field is listed and the agent can type into it.
3. **Given** a page that loads its content after the first paint, **When** the agent navigates, **Then** the call returns after the network and layout have settled, within a time limit.
4. **Given** two agents signed in to the same site, **When** each opens it, **Then** each sees only its own sign-in.
5. **Given** a password field, **When** the agent tries to type into it or read it, **Then** it is refused, as in 075.
6. **Given** a conversation that used the 075 tools, **When** the agent calls them after the change, **Then** they keep their names and inputs, so nothing changes for the model.

---

### User Story 4 - Updating keeps my work (Priority: P2)

I update from the WebKit build and everything is still there. The app tells me once that agents need to sign in to sites again.

**Why this priority**: The switch must not cost people their data. Losing browser sign-ins is acceptable if people are told.

**Independent Test**: Update a populated workspace through the in-app updater and check its data and the one-time notice.

**Acceptance Scenarios**:

1. **Given** a workspace used with the previous build, **When** the app updates, **Then** every agent, conversation, file and setting is intact.
2. **Given** agents with browser sign-ins, **When** the app first starts on the new engine, **Then** one notice says they must sign in again, and the old browser profiles are removed.

---

### Edge Cases

- **An OS version the new engine doesn't support**: the updater does not offer the update there.
- **The engine fails to start**: the app shows an error naming the cause, not a blank window.
- **A page in the agent's browser crashes**: only that tab fails, and the agent's tool call reports it.
- **Linux without unprivileged user namespaces** (e.g. AppImage on Ubuntu 23.10+): see FR-005.
- **The automation connection to a tab drops**: the call in flight fails with a clear error, and the next call reconnects or reports the tab closed.
- **A page opens a pop-up or a new tab**: it becomes one of the agent's tabs, within the 075 limits, and is driven the same way.
- **The stream is slower than the page** (a heavy video page): the card drops frames rather than falling behind.
- **The person takes over**: the stream continues, so the card keeps showing what the person does in the window.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The desktop app MUST render its interface with one bundled Chromium, the same version on macOS, Linux and Windows.
- **FR-002**: The agent's browser MUST run on that same engine.
- **FR-003**: Every desktop feature that works today MUST keep working: tray, notifications, deep links, file dialogs, single instance, updater, file streaming, web access, the desktop transport and the 075 browser.
- **FR-004**: Browser features that work on only some platforms today MUST work on all three: page pictures, a smooth live card, mute, per-agent sign-ins, downloads and take over.
- **FR-005**: Pages opened by the agent's browser MUST be sandboxed wherever the engine can sandbox them. Where it cannot (Windows in the current alpha; Linux without user namespaces), the app MUST tell the person once that the agent's browser runs without a sandbox on this system.
- **FR-006**: Everything spec 075 keeps out of a page's reach MUST stay out of reach: app commands, the app's schemes, and navigation to them. The interface's content-security rules MUST apply unchanged.
- **FR-007**: Updating from the WebKit build MUST keep all workspace data. The app MUST show the "sign in again" notice once and MUST remove the old browser profiles.
- **FR-008**: WebKit-only workarounds in the WebUI, design library and app MUST be removed.

**The agent's browser on the automation protocol**

- **FR-009**: The agent's browser MUST drive pages through Chromium's automation protocol, replacing the injected driver script: navigation, reading the page, clicks, typing, scrolling, waits, pictures, downloads and mute.
- **FR-010**: Clicks, typing and scrolling MUST reach the page as trusted input.
- **FR-011**: Reading a page MUST include cross-origin frames and shadow roots, and MUST keep 075's stable element references (never reused within a browser).
- **FR-012**: Navigation and actions MUST wait for the page to settle (load, network quiet, layout stable), bounded by a time limit, instead of a fixed or script-guessed delay.
- **FR-013**: The live card MUST show a stream of frames that the engine pushes when the page paints. It MUST produce no frames while the page is still, and MUST stop when no card is watching. Frames are never stored, as in 075.
- **FR-014**: Page pictures given to the agent MUST come from the same protocol on every platform. The per-platform picture code MUST be removed.
- **FR-015**: The automation protocol MUST be reachable only from inside the app. No network port is opened, and no page or other process can connect to it.
- **FR-016**: The agent MUST NOT be able to type into or read a password field (as in 075). This rule MUST hold even though the protocol itself permits it.
- **FR-017**: The tools the model sees MUST keep their names, inputs and result shapes from 075. Their descriptions change only where a behavior really changed.
- **FR-018**: Pop-ups and new tabs a page opens MUST become the agent's tabs under 075's limits (4 browsers, 8 tabs, 10 idle minutes).

### Key Entities

- **Engine**: the bundled Chromium; one version per release, updated with the app.
- **Agent browser profile**: an agent's sign-ins, kept per agent as in spec 075. Profiles from the WebKit build are not carried over.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A reference set of 20 screens in both themes matches across the three platforms.
- **SC-002**: The WebUI, design library and app contain no WebKit-only workarounds.
- **SC-003**: All 075 browser acceptance scenarios pass on all three platforms.
- **SC-004**: While the page changes, the live card shows at least 24 frames a second. Each change appears within 200 ms. While the page is still, the card shows no frames.
- **SC-007**: On the test pages (trusted input only, cross-origin frame, closed shadow root, late-loading content), the agent completes every task, where the 075 browser fails at least the first three.
- **SC-008**: No browser code is specific to one platform, apart from what the engine itself requires.
- **SC-005**: Cold start is no slower than the previous build on the same machine.
- **SC-006**: Every workspace updated in testing keeps all its data.

## Assumptions

- The app moves to the Tauri 3 alpha, because the Chromium runtime is not available in Tauri 2. The alpha's API may change before the stable release.
- Downloads grow by a few hundred megabytes and the app uses more memory. Both are accepted in exchange for uniformity.
- Minimum OS versions follow what the engine supports.
- The only new UI is the one-time sign-in notice, the sandbox notice and the startup error. They reuse existing components and are mocked up before they are built.
- Mobile is out of scope.
- This spec reverses 075's choice to stay off any one browser's automation protocol. That choice existed only because each platform had a different engine.
- Take over stays the browser's own window, as in 075. Taking over inside the card, by sending the person's input to the page through the protocol, is a follow-up and not part of this spec.
- Tauri's Chromium runtime lets the app send and receive automation messages per webview in-process, with no debugging port. The plan confirms this, including streamed frames.
