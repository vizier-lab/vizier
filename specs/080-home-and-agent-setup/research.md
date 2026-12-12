# Research: Home as a Starting Page, and Simpler Agent Setup

Read against master at `0a9f7aee` (Metavizier merged). Items under "Still to check" are open.

## R1. "Waiting for you" is one server read, with nothing stored

- **Decision**: `GET /api/v1/overview/waiting`, built in `vizier_core::service::overview` beside the existing Home reads. It merges three sources, newest first: pending question sets, open sensitive asks, failed agents.
- **Sources**: `QuestionStorage::open_question_sets_all`, `SensitiveAskStorage::open_sensitive_asks_all`, and `agents::views::read_health` (the published view, never a running agent's memory: `scripts/048-agent-state-read-check.sh`).
- **Who sees what**: a question or ask is the person's when its session is a WebUI or app channel of theirs (`http__<user>__`, `app__<user>__`) and they can still view the agent. App sessions only where `apps::enabled`. A failed agent shows only to someone allowed `AgentAction::EditConfig`.
- **Discord, Telegram and WhatsApp questions are left out**: they are asked of a channel, not a person, and the WebUI can only read those chats. The spec's edge case about answering there needs its wording narrowed.
- **Alternatives**: merging in the browser (puts access rules in the client); a stored "waiting" table (a second source of truth).

## R2. "Recent" needs a bounded read across agents

- **Decision**: `GET /api/v1/overview/recent`, in `service/conversations.rs`, sharing `kind_of` and the item building with the existing per-agent `list`.
- **Why not call `list` per agent**: `conversation_rows` aggregates an agent's whole history, once per agent, under the connection lock. With many agents that misses SC-004.
- **Storage**: one new `SessionStorage` method grouping `session_history` for the visible agents since a given time, using `idx_sh_agent_time`. Ask for the last 30 days first and drop the bound only if fewer than five remain after filtering. No schema change, so no PostgreSQL migration.
- **Filters**: `ReadPlatformChats` per agent for platform chats, as in `list`. Consultations, tasks, dreams and subagents are left out; side chats are never stored. App conversations are left out (spec Assumptions).
- **Working** comes from `VizierSessionDetail.is_thinking`. **Unread** comes from the notifications store (`GET /notifications/chats`), which exists for WebUI conversations only, so platform chats are never bold.

## R3. Staying current

- **Decision**: reuse the inbox stream. When a question set or sensitive ask opens or closes in a person's web conversation, publish the existing `InboxEvent::Stale { user }`, which arrives as `resync`. Home re-reads on `resync` and `notification`, plus the 30 s poll today's Home already has while visible.
- **Alternative**: a new frame type. Not needed; `resync` already means "what you hold may be out of date".

## R4. Sending from Home

- **Decision**: reuse `screens/chat/Composer.tsx`. Sending makes a topic id (`nanoid(10)`, as `routes/chat.tsx` does), opens `/{agent}/chat/{topic}` and hands over text, files, voice and the spoken-reply choice through a small in-memory store (`stores/handoff.ts`).
- **Waiting for the socket**: `useConnection.send` returns `false` and drops the frame when the topic has no socket yet. So `ChatView` takes the handoff only once the connection is `open`, sends it once and clears it. If sending fails, the text goes back into the chat's box, so nothing typed is lost.
- **Agent choice** goes in the existing `footTrailing` slot, under the box. The default is `stores/nav.ts` `lastAgent`, else the most recently used agent that isn't failed.

## R5. First run

- **Provider**: reuse `screens/providers/ConnectForm.tsx`, as `ProviderConnectPanel` does, including providers that sign in rather than take a key.
- **The key check runs in the wrong order**: `ConnectForm` saves, then tests, and keeps a failed key saved. `providers::upsert` checks only the shape of the fields. `providers::test` already accepts unsaved credentials in its body, so the first run tests first and saves only when the test passes (FR-013). This needs a `checkFirst` prop on `ConnectForm` and an optional body on the WebUI's `testProvider`; the server is unchanged. Settings keeps today's order.
- **Progress** is the agents store's `setups` (inbox `setup` frames). `createAgent` resolves when the build is done, then the chat opens.

## R6. Creating an agent

- **One draft** shared by Guided and Custom: `AgentForm` plus the chosen addons with their settings and the self-management choices.
- **One create routine**, moved out of `NewAgentDialog.tsx`: `createAgent`, then `setGrant` per family, then `createIntegration` per addon, each failure reported without undoing the agent.
- **Permissions**: addons and self-management need `agents:integrations` even for the agent's owner (`AgentAction::feature_limit`). A role with `agents:create` alone must not be offered the addon abilities, so the rule for offering them checks both that and the addon's own `required_permission`.
- **Turn limit**: the 10 minutes is in `emptyForm()` and again in `toInput()` in `lib/agentForm.ts`; the server's default is already `60m`. Both change. `fromDetail` keeps a saved value.
- **Picture before creation**: `CreateAgentRequest.avatar_url` exists; `toInput` must send `avatar_url` when there is no `base`.

## R7. One page for Custom and Config

- **Decision**: one `AgentSettings` body used by `routes/agent-config.tsx` and by `routes/agent-new.tsx`, which becomes the Custom page at `/agents/new` instead of a redirect. `?new=1` keeps opening the Guided or Custom choice. `?tab=` links scroll to the matching section.
- **Self-management in Config** is loaded with `getGrants` and saved with Save through `setGrant`, for changed families only. It is compared apart from `configChanged`, so it never rebuilds the agent. `can_manage` decides whether it is read-only.
- **Leaving**: `useBlocker` plus `beforeunload`, as in `routes/settings-appearance-edit.tsx`.
- **Addon settings** reuse `AddonDialog` and `AddonWarning`, already drawn from the declared fields.

## R8. The activity dots

- **Decision**: add `all` to `ActivityQuery`, `true` by default. Home sends `all=false` and gets up to `MAX_ROWS` (six) agent rows with no "All N" row; other callers are unchanged. With seven or more agents the most active six are shown.
- **Drawing**: `ActivityGrid` already sizes for one row and has `compact`. A `bare` variant (no frame, no summary or filters) goes into `design/` with its story; filters ("Most active", "Mine"…) are not shown on Home.

## R9. Delivery

Three parts, each usable alone: (1) first run and Guided, (2) Home with the two reads, (3) Config and Custom. No new dependency, feature flag or schema change. New components go in `design/` with a story before `webui/` uses them.

## Checked

- `ConnectForm` saves and then tests (R5).
- `useConnection.send` drops a frame while there is no socket (R4).
- `ActivityGrid` handles one row and a compact size, so a `bare` variant is enough (R8).
- Every current Config field has a place in the mockup's sections. Live voice is not in the form today (`toInput` never sends it), so it stays out.

## Baseline

Checked on Windows before this feature changed anything they touch:

- `design`: the Dialog (Open), NotificationItem, Picker (Empty, First Load) and SetupItem stories fail under `npx vitest run`, in both themes.
- `lint:tokens`: 21 findings in `design/src` and 30 in `webui/app` already exist. This feature adds none.
