# Research: User Profile

## R1. Drawing Lorelei faces

- **Decision**: `@dicebear/core` and `@dicebear/styles` 11.2.1, pinned exactly, in `design/`. Draw to an SVG data address in the client, cached by choices.
- **Rationale**: the approved mockup already uses them. The style file is about 125 KB of drawings, far beyond a few hand-written lines. They make no network calls. Code is MIT, Lorelei is CC0 by Lisa Wischofsky; the licence text ships with the other notices.
- **Alternatives**: DiceBear's web API (sends data out, needs internet: refused by the spec); drawing in Rust (a second implementation to keep identical); storing a picture per person (stale on style fixes, more storage).

## R2. The same face everywhere, for good

- **Decision**: the default face is a pure function of `user_id`, moved from the mockup's `lookOf` with its `HELD` list. Nothing is stored until the person saves. A saved face stores every part and color, not a seed. Golden tests pin the default parts of ten ids and the drawing of five faces.
- **Rationale**: the id never changes, a username can. Storing the parts means a changed algorithm cannot alter a saved face. A part a client does not know falls back to that account's default part.
- **Alternatives**: seeding from the username (changes on rename, reused by a later account); storing a default at creation (needs a backfill for everyone).

## R3. Where profile data lives

- **Decision**: new `#[serde(default)]` fields in `UserProfile`, stored as JSON in `user_profile.data`. Changes go through one storage call that reads, patches and writes in a transaction. Deleting a user also deletes the `user_profile` row, which today's delete leaves behind.
- **Rationale**: no migration on either database and old rows read as empty. Today's read-then-write in the service could lose a field when two windows save together.
- **New-user mark**: `welcome: bool`, set by one helper called by the three real creation paths (`setup::first_user`, `users::create`, the app's `setup_owner`). Not in `create_user`, which the old-storage import also uses for existing people. If the mark cannot be written, the account still works and only the step is missed.
- **Alternatives**: columns (two migrations and a #82 entry for nothing we query often).

## R4. What an agent is told, and when

- **Decision**: a `## Who is writing` section in the per-request context block ([contract](contracts/agent-context.md)), built at the start of a turn from `VizierRequest.sender.user_id`. Values are JSON strings on one line each.
- **Rationale**: the block rides the newest message, is never stored or replayed, and leaves the system prompt cacheable. The sender is set only by the code that authenticated them. A quoted string cannot close its own quotes, so the text cannot pose as another section.
- **Who counts**: typed or spoken messages, answers to a question and side chats, from a sender that is present and not `limited`, with no `app_origin`. Everything else gets no section, silent group reading included: there the person is not talking to the agent. The match is exhaustive, so a new kind of request must be decided. `Asker`'s own rule is not reused because it refuses side chats, which are the person's words.
- **Joined messages**: the block is not rebuilt mid-turn, so only the starter's notes are ever present. For a different person's joined message, only their public name and bio are added.
- **Helpers and consulted agents** get nothing. The spec allows helpers; leaving them out is simpler and safer.
- **Owner block**: gains the owner's display name and bio, both public. Never the notes.
- **Alternatives**: notes in `OWNER.md` (shown in every visitor's turn); a tool to fetch notes (agents would forget, and any agent could ask about anyone).

## R5. Photos

- **Decision**: the client crops to 512×512 and uploads with the existing file upload, then saves the profile with that file's id. The server requires that the caller is the upload's recorded owner, reads at most 2 MB, checks the real format (PNG, JPEG, WebP) and the size (square, 64 to 1,024 px) before decoding, decodes, and writes a **new** file: JPEG when opaque, PNG otherwise. The profile points at the new file.
- **Rationale**: uploads already work in the browser and over the app's IPC. Re-encoding drops location and camera data and animation. Because a new file is made, nobody can adopt another's file and the face does not depend on a chat attachment.
- **Reading**: `files::may_read` also allows any signed-in person when the file is somebody's profile photo. Each photo has its own id, so browsers may cache it forever and a changed photo is a new address.
- **Deleting**: after the profile is saved, the previous photo is deleted, and so is the raw upload unless a conversation uses it. A failed delete leaves an unused file for Cleanup. Cleanup's "is it in use" check must learn about profiles, or it would delete live photos.
- **Alternatives**: a dedicated upload route (a second path through IPC and gRPC); storing the image in the database.

## R6. Reaching open screens

- **Decision**: `InboxEvent::PersonChanged { user_id }` becomes the frame `person_changed`, sent to every signed-in connection. A client holding that person reads them again. On `hello` after a reconnect and on `resync` it re-reads all it holds.
- **Rationale**: the stream is always open and older clients ignore unknown frames. An id alone tells nothing about a person one has not met, and only screens showing them ask again.
- **Alternatives**: the whole person in the frame (broadcasts names to all); polling.

## R7. Agents on the card, at 1,000 agents

- **Decision**: one query returns id and name of agents both may use, by owner, `agent_share` with the `chat` grant, or a role that sees all. A second finds the viewer's newest message per agent in their own web conversations. The service picks four (newest first, then by name) and loads only those.
- **Rationale**: `agents_visible_to` loads and decrypts each agent's settings, and Home's `recent` runs a query per agent. Both are too slow for a hover. A test compares the query with `can_view_agent` over every mix of owner, grants and roles.
- **Recency** counts web conversations only, not Discord or Telegram. It affects order, never which agents or the count.
- **Privacy**: everything returned is a subset of what the viewer may use, and the answer has the same form whatever else the person has.

## R8. Linking messages to people

- **Decision**: match by the `sender.user_id` already saved with each message, now documented in the API. Messages without it show the stored username with a face drawn from that text, and no card, unless they are the viewer's own.
- **Rationale**: a username can be reused after a deletion. The id cannot.

## R9. Older servers and apps

- **Decision**: raise the API minor by one and add no fallback. The app already requires its own minor, so it refuses older servers with a clear message; an older app works with a newer server and ignores the new fields and frame.
- **Alternatives**: lowering the app's required version to support servers without profiles (a policy change for the whole app, out of place here).

## R10. Name, bio and notes as text

- **Decision**: the server trims, removes control and text-direction characters, and turns line breaks in name and bio into spaces. Notes keep line breaks. Lengths count Unicode characters and over-long text is refused (422), never cut.
- **Rationale**: the same rule in one place for every client, and the card cannot be disturbed by odd characters.
