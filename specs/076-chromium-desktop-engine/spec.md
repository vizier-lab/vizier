# Feature Specification: Chromium Desktop Engine

**Feature Branch**: `076-chromium-desktop-engine`

**Created**: 2026-12-09

**Status**: Draft

**Input**: User description: "currently we use tauri 2.0 with webkit engine, this cause several issue related to uniformity of design and feature like in app browser, have limited capabilities and performance, i want to update to tauri + chromium engine"

Clarified on 2026-12-09: use Tauri's Chromium runtime (https://v3.tauri.app/develop/cef/). Chromium ships inside the app on every desktop platform, Windows included.

## Context

The desktop app draws its interface, and every page the agent's browser opens (spec 075), with the operating system's web engine: WebKit on macOS and Linux, WebView2 on Windows. As a result, screens render differently per platform, several browser features work on only one platform (075 `research.md` R16), and the app is held back by the oldest system engine it supports.

This feature moves the desktop app to one bundled Chromium, the same version on macOS, Linux and Windows, for both the interface and the agent's browser. The server edition and the WebUI opened in a person's own browser are unchanged.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The app looks and behaves the same everywhere (Priority: P1)

On macOS, Linux and Windows, every screen looks and behaves the same, and matches Storybook in Chrome.

**Why this priority**: Uniformity is the main reason for the change.

**Independent Test**: Open the same reference screens on all three platforms in both themes and compare them.

**Acceptance Scenarios**:

1. **Given** the new app on each platform, **When** I open the same screen at the same size and theme, **Then** the screens match apart from the window frame and font smoothing.
2. **Given** a WebKit-only workaround in the WebUI or design library, **When** the new engine ships, **Then** the workaround is gone and the feature works as it does in Chrome.

---

### User Story 2 - The agent's browser works fully on every platform (Priority: P1)

The agent's browser behaves the same everywhere. The live card is smooth, mute works, each agent's sign-ins stay separate, and sites see a current Chrome.

**Why this priority**: The in-app browser is the feature most held back by the current engines.

**Independent Test**: Run spec 075's browser acceptance scenarios on all three platforms with dummyplug and a test site.

**Acceptance Scenarios**:

1. **Given** an agent browsing on any platform, **When** the page changes, **Then** the card under the trail follows it smoothly.
2. **Given** two agents signed in to the same site, **When** each opens it, **Then** each sees only its own sign-in, on every supported OS version.
3. **Given** a browser feature that works on only one platform today, **When** it is used on another, **Then** it works there too.

---

### User Story 3 - Updating keeps my work (Priority: P2)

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

### Key Entities

- **Engine**: the bundled Chromium; one version per release, updated with the app.
- **Agent browser profile**: an agent's sign-ins, kept per agent as in spec 075. Profiles from the WebKit build are not carried over.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A reference set of 20 screens in both themes matches across the three platforms.
- **SC-002**: The WebUI, design library and app contain no WebKit-only workarounds.
- **SC-003**: All 075 browser acceptance scenarios pass on all three platforms.
- **SC-004**: The live browser card shows at least 24 updates a second while the page changes.
- **SC-005**: Cold start is no slower than the previous build on the same machine.
- **SC-006**: Every workspace updated in testing keeps all its data.

## Assumptions

- The app moves to the Tauri 3 alpha, because the Chromium runtime is not available in Tauri 2. The alpha's API may change before the stable release.
- Downloads grow by a few hundred megabytes and the app uses more memory. Both are accepted in exchange for uniformity.
- Minimum OS versions follow what the engine supports.
- The only new UI is the one-time sign-in notice, the sandbox notice and the startup error. They reuse existing components and are mocked up before they are built.
- Mobile is out of scope.
