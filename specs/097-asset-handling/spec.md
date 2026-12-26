# Feature Specification: Safe and Fast Asset Handling

**Feature Branch**: `097-asset-handling`

**Created**: 2026-12-26

**Status**: Draft

**Input**: User description: "let's fold all of this into a single spec", referring to the discussed proposals about attachments, artifacts and especially images: safe file serving, thumbnails and previews, preview caching, a fleet role for file handling (decided against for now), smaller images for models, upload streaming and limits, and the fleet's handling of uploads and attachment reads.

## Terms

- **File**: anything a person attaches to a conversation or an agent produces in one.
- **Artifact**: a file an agent keeps permanently; its content can be replaced.
- **Preview**: a reduced copy of an image, made for showing on screen.
- **Cluster**: one installation running on several machines that share data and file storage.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Opening a file is never dangerous (Priority: P1)

A person opens a file someone attached or an agent produced, whether inside Vizier or by following its address directly. Nothing in the file can act as that person or read their sign-in.

**Why this priority**: Files are served from the same place as Vizier itself. A web page or vector image opened directly can likely run as Vizier and take the sign-in token.

**Independent Test**: Upload a web page and a vector image that each try to read the sign-in, open their addresses directly, and confirm neither can.

**Acceptance Scenarios**:

1. **Given** an uploaded file that contains script, **When** a signed-in person opens its address directly, **Then** the script cannot read anything belonging to Vizier or send requests as that person.
2. **Given** an artifact that contains script, **When** its content address is opened directly, **Then** the same protection applies.
3. **Given** images, documents, sound and video that preview in Vizier today, **When** this change is in place, **Then** they still preview and download as before.

---

### User Story 2 - Files work the same on a cluster (Priority: P1)

A person running Vizier on several machines attaches a file, or an agent reads one. It succeeds every time and leaves exactly one stored copy.

**Why this priority**: Every machine currently appears to answer the same file request. This can fail an upload that worked and leave unused copies in storage.

**Independent Test**: Run at least three machines together, upload and read many files, then compare what was stored with what was requested.

**Acceptance Scenarios**:

1. **Given** a cluster of three machines, **When** a file is uploaded, **Then** the upload succeeds and exactly one copy is stored.
2. **Given** the same cluster, **When** an agent reads an attachment, **Then** no temporary copy remains afterwards.
3. **Given** a single machine, **When** files are uploaded and read, **Then** behaviour is unchanged.

---

### User Story 3 - Images appear quickly and are not downloaded twice (Priority: P2)

A person browses a conversation or the artifact gallery full of large images. Cards fill in quickly, large images show a picture instead of only their name, and coming back does not download them again.

**Why this priority**: This is the slowness people see. Today a card downloads the whole image, gives up above 8 MB, and downloads it again on the next visit.

**Independent Test**: Fill a gallery with large photos, open it, leave and return, and measure what is transferred each time.

**Acceptance Scenarios**:

1. **Given** an image larger than 8 MB, **When** its card is shown, **Then** the card shows a picture of it.
2. **Given** a large image, **When** it is opened in the preview window, **Then** a screen-sized version is shown and the original is available for download and close inspection.
3. **Given** images already viewed, **When** the person returns or reloads the page, **Then** they appear without being downloaded again.
4. **Given** an artifact whose content was replaced, **When** it is viewed again, **Then** the new content is shown, never the old.
5. **Given** an image stored before this change, **When** it is first shown, **Then** it gets a preview like a new one.
6. **Given** an image whose preview cannot be made, **When** its card is shown, **Then** the card falls back to what it shows today and the original can still be downloaded.

---

### User Story 4 - Large images work with agents and cost less (Priority: P3)

A person sends a large photo to an agent. The agent can see it, without the request being refused for size and without paying for detail the model cannot use.

**Why this priority**: It saves money on every later turn that includes the image, and avoids failures, but conversations work today for modest images.

**Independent Test**: Send an image above the model provider's limit and confirm the agent answers about it, then check the size of what was sent.

**Acceptance Scenarios**:

1. **Given** an image larger than the model can use, **When** it is sent to the agent, **Then** the model receives a reduced copy and the stored original is unchanged.
2. **Given** an image already within the limit, **When** it is sent, **Then** it reaches the model unaltered.
3. **Given** a long conversation with a large image, **When** later turns include it, **Then** the reduced copy is used each time.
4. **Given** an agent tool that needs the file itself, **When** it reads the image, **Then** it gets the original.

---

### User Story 5 - Upload limits are enforced and clearly explained (Priority: P3)

A person uploads a file. Large allowed files upload reliably; files over the limit are refused with a message that says the limit.

**Why this priority**: The limit exists only in the web page, so anything else can send a file of any size and exhaust the server.

**Independent Test**: Send files just under and just over the limit, both from the web page and directly to the server.

**Acceptance Scenarios**:

1. **Given** a file over the limit, **When** it is sent by any client, **Then** the server refuses it, stores nothing and states the limit.
2. **Given** several maximum-size files uploaded at once, **When** they arrive, **Then** server memory does not grow in proportion to their total size.
3. **Given** a client built for the current upload method, **When** it uploads an allowed file, **Then** it still works.

### Edge Cases

- A small file that claims enormous image dimensions must be refused for previewing, not decoded.
- A photo with rotation information must show upright in previews and to the model.
- Animated images show a still preview; the original still animates when opened.
- Transparent images keep their transparency.
- A file whose name does not match its content must not become dangerous or be shown as something it is not.
- Many people requesting previews of new images at once must not stall chat or other requests.
- Two requests for the same missing preview must not leave duplicate or partial copies.
- Deleting a file or artifact, or replacing an artifact, must remove its previews.
- A preview must be no easier to obtain than its original.
- An upload interrupted part way must leave nothing behind.
- During an upgrade, a cluster running old and new versions together must still handle files.

## Requirements *(mandatory)*

### Functional Requirements

**Safety**

- **FR-001**: Files and artifacts served to a browser MUST NOT be able to run as part of Vizier, whatever their name or content.
- **FR-002**: The browser MUST NOT be allowed to reinterpret a file as a different type from the one it is served as.
- **FR-003**: Previewing and downloading inside Vizier MUST keep working for every file type supported today.

**Cluster**

- **FR-004**: Each upload MUST be stored exactly once, however many machines are running.
- **FR-005**: Reading a file MUST NOT leave temporary copies behind, however many machines are running.
- **FR-006**: An upload MUST NOT be reported as failed because another machine handled it.

**Previews and caching**

- **FR-007**: The system MUST provide previews of common still and animated raster images in a card size and a screen size.
- **FR-008**: Previews MUST be made when first needed, kept for reuse by every machine, and work for files stored before this change.
- **FR-009**: Cards, lists and the preview window MUST use previews; the original MUST be fetched only for download, close inspection, or when it is already smaller than the preview.
- **FR-010**: A file that cannot be previewed MUST still be listed and downloadable.
- **FR-011**: Browsers MUST be able to reuse content that cannot change without downloading it again, and MUST NOT store it in caches shared between people.
- **FR-012**: Replaced artifact content MUST be shown on the next view.
- **FR-013**: Previews MUST follow the same access rules as their originals and be removed with them.
- **FR-014**: Making previews MUST be bounded in concurrency, memory and image dimensions so other work stays responsive.

**Models**

- **FR-015**: An image larger than the model can use MUST be reduced before it is sent, leaving the stored original untouched.
- **FR-016**: Agent tools and downloads MUST continue to receive originals.

**Uploads**

- **FR-017**: The server MUST enforce a maximum upload size, 25 MB by default, which an administrator can change.
- **FR-018**: A refused upload MUST say why and state the limit, and the web page MUST show that limit rather than its own fixed value.
- **FR-019**: Receiving a file MUST NOT require holding the whole file in memory.
- **FR-020**: Existing upload clients MUST keep working.

### Key Entities

- **File**: a stored upload or agent output, with a name, type, size and content that never changes once stored.
- **Artifact**: an agent-owned permanent file whose content is replaced as new versions.
- **Preview**: a reduced copy tied to one exact content of one file; disposable and can be made again at any time.
- **Upload limit**: the largest file the installation accepts.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: None of the test files containing script can read the sign-in or act as the person, on any serving address.
- **SC-002**: Across 100 uploads on a three-machine cluster, all succeed, exactly 100 files are stored and no temporary copies remain.
- **SC-003**: Opening a gallery of 30 photos of 5 MB each transfers less than 10% of their total size.
- **SC-004**: Once previews exist, every card on that gallery shows its picture within 2 seconds on a typical home network.
- **SC-005**: Returning to a gallery already viewed transfers no image content.
- **SC-006**: 100% of supported still images up to the upload limit can be discussed with an image-capable agent without a size refusal.
- **SC-007**: Ten simultaneous maximum-size uploads raise server memory by less than the size of two such files.
- **SC-008**: While 30 previews are being made, chat responses show no noticeable delay.

## Out of Scope

- A dedicated file or media role for clusters. Revisit if preview work measurably competes with chat.
- Previews for PDF, video, office documents and vector images beyond what is shown today.
- Changing who may open a file. An uploaded file's address remains enough to open it.
- Resuming interrupted uploads.

## Assumptions

- Script in served files and repeated handling of file requests on a cluster were found by reading the code. Each must be reproduced by a failing test before it is fixed.
- All machines in a cluster use the same file storage.
- The existing 25 MB web limit is the right default.
- Files arriving from chat platforms stay bounded by each platform's own limits and the same server maximum.
- Previews reuse the existing card and preview window designs. Any visible change, such as a new loading or refusal state, is mocked up before it is built.
- The desktop app must get the same results, though how it reuses downloaded content may differ and needs its own check.
- Delivery order follows priority, and the safety fix can ship on its own first.
