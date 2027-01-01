# Feature map

Quick-lookup map from product features to their entry-point files across the workspace. Read this before searching the repo so you can jump straight to the right modules.

Keep it current: when a change adds, removes, renames, or moves a feature's entry points, update the matching row here in the same commit.

Path prefixes used below:
- `core/` = `crates/vizier-core/src/`
- `http/` = `crates/vizier-http/src/`
- `cli/` = `crates/vizier/src/`
- `ui/` = `webui/app/routes/`
- `app/` = `app/src-tauri/src/`
- `arch/` = `docs/architecture/`

## Agents & Identity

| Feature | Core | HTTP | WebUI | CLI / Arch |
|---|---|---|---|---|
| Agent lifecycle & runtime | `core/agents/`, `core/agents_client.rs`, `core/runtime.rs`, `core/service/agents.rs`, `core/service/agent_patch.rs` | `http/api/v1/agents/mod.rs`, `http/api/v1/agent_changes.rs` | `ui/agent-new.tsx`, `ui/agent-config.tsx`, `ui/agent-details.tsx`, `ui/settings-agent-changes.tsx` | `cli/agent.rs`, `arch/agents.md`, `arch/runtime.md` |
| Core identity (`core/soul`) & revisions | `core/storage/sqlite/core_revision.rs`, `core/schema/revision.rs` | `http/api/v1/agents/core.rs` | `ui/agent-details.tsx` | `arch/agents.md` |
| Agent and person portraits (hover card on any face or name) | — | — | `design/src/components/AgentPortrait/`, `design/src/components/PersonPortrait/`, `webui/app/screens/shared/LivePortrait.tsx`, `webui/app/screens/shared/LivePersonPortrait.tsx`, `webui/app/layouts/AppShell.tsx` | — |
| Top of a page (dots, agent color in chat, content fading under the title) | — | — | `design/src/components/PageCrown/`, `design/src/components/PageBar/`, `webui/app/screens/shared/TopOverlay.tsx` | — |
| Full file preview (picture at its own size, strip of files; documents) | — | — | `design/src/components/FilePreview/` (`FittedPreview`), `webui/app/screens/shared/FilePreviewModal.tsx`, `webui/app/lib/pictures.ts` (`useThumbs`) | `DESIGN.md` |
| Picture cards (light from the picture, one being drawn, preview on hover) | — | — | `design/src/components/{PictureLight,DotField,PicturePreview,FileCard}/`, `webui/app/screens/shared/FileStrip.tsx`, `webui/app/lib/sessionFiles.ts` (`drawingIn`), `webui/app/layouts/AppShell.tsx` | — |
| Agent export / import (`.vz`, Vizierfile) | `core/agent_file/`, `core/service/agent_file.rs` | `http/api/v1/agents/agent_file.rs` | `ui/agent-export.tsx`, `ui/agent-import.tsx`, `webui/app/screens/agents/{export,import}/`, `webui/app/lib/{exportChoice,importDraft,importDrop,importKind}.ts`, `webui/app/screens/shell/openImportFile.ts`, `design/src/components/AgentFileCard/` | `cli/agent_file.rs` |
| Subagents & detached scripts | `core/agents/subagents.rs`, `core/agents/subagents/files.rs`, `core/agents/detached/`, `core/agents/handoff.rs` | `http/api/v1/agents/subagents.rs`, `http/api/v1/agents/detached.rs` | `ui/chat.tsx` | `arch/tools.md` |
| Consultations (agent-to-agent) | `core/consultations/` | — | — | `arch/consultations.md` |
| Questions & sensitive input | `core/questions/` | `http/topic.rs` | `ui/chat.tsx` | `arch/tools.md` |

## Memory, Search & Learning

| Feature | Core | HTTP | WebUI | CLI / Arch |
|---|---|---|---|---|
| Memory bundles, revisions & embeddings | `core/service/memory.rs`, `core/storage/memory.rs`, `core/storage/memory_bundle.rs`, `core/storage/sqlite/memory.rs`, `core/storage/sqlite/memory_revision.rs`, `core/embedding/`, `core/local_models.rs`, `core/indexer/` | `http/api/v1/agents/memory.rs`, `http/api/v1/agents/link_targets.rs`, `http/api/v1/embedding.rs` | `ui/memory.tsx` | `arch/storage.md` |
| Dream cycle & learning journal | `core/learning/`, `core/scheduler/dream/`, `core/service/learning.rs`, `core/service/dream.rs`, `core/storage/learning.rs`, `core/storage/dream_journal.rs` | `http/api/v1/agents/learning.rs`, `http/api/v1/agents/dream.rs` | `ui/agent-learning.tsx` | `arch/scheduler.md` |
| Omnisearch | `core/service/search/` | `http/api/v1/search.rs` | `webui/app/screens/search/`, `webui/app/stores/omnisearch.ts` | `specs/088-omnisearch/` |

## Tools, Sandbox & Extensibility

| Feature | Core | HTTP | WebUI | CLI / Arch |
|---|---|---|---|---|
| Built-in tools & code mode sandbox | `core/agents/tools/`, `core/sandbox/` | — | — | `arch/tools.md` |
| Skills | `core/skill/`, `core/agents/tools/skill/` | `http/api/v1/skills.rs`, `http/api/v1/skill_support.rs`, `http/api/v1/agents/skills.rs` | `ui/skills.tsx`, `ui/skill.tsx`, `ui/skill-edit.tsx` | `cli/skill.rs`, `arch/agents.md` |
| Custom tools (Functions) | `core/custom_tools/`, `core/service/custom_tools.rs`, `core/storage/custom_tool.rs` | `http/api/v1/agents/custom_tools.rs` | `ui/functions.tsx`, `ui/function.tsx`, `ui/function-edit.tsx` | `arch/tools.md` |
| Generative UI & client tools | `core/ui_pages/`, `core/agents/tools/webui/` | `http/api/v1/agents/ui_pages.rs`, `http/ui_frame.rs` | `ui/chat.tsx` | `arch/tools.md` |
| Artifacts & session files | `core/artifacts/`, `core/session_files/`, `core/file_manager/` | `http/api/v1/agents/artifacts.rs`, `http/api/v1/files.rs` | `ui/artifacts.tsx` | `arch/agents.md` |
| Uploads: limit, progress, parts from the desktop app | `core/service/files.rs`, `core/config/mod.rs` (`UploadsConfig`) | `http/api/v1/files.rs` | `webui/app/lib/upload.ts`, `webui/app/screens/chat/Composer.tsx`, `design/src/components/UploadTile/`, `webui/app/api/transport/tauri.ts`; app: `app/src-tauri/src/uploads.rs` | `arch/config.md`, `arch/desktop.md` |
| Who may read an upload | `core/service/files.rs` (`may_read`), `core/service/topics.rs` (`may_open`), `core/storage/upload.rs`, `core/storage/sqlite/upload.rs`, `core/storage/migrations/upload_link_fill.rs` | `http/api/v1/files.rs`, `http/auth/middleware.rs` (`files_cookie`) | `webui/app/api/transport/common.ts` (`setFilesCookie`) | `arch/storage.md` |
| Smaller copies of images (previews, images for models) | `core/previews/`, `core/schema/request.rs` | `http/api/v1/{files,range}.rs` | `webui/app/lib/{fileUrls,pictures}.ts` | `arch/storage.md`, `arch/providers.md` |
| Agent & global secrets, secret references | `core/secrets/`, `core/service/secrets.rs`, `core/service/global_secrets.rs`, `core/integrations/resolve.rs`, `core/integrations/references.rs` | `http/api/v1/agents/secrets.rs`, `http/api/v1/global_secrets.rs` | `ui/secrets.tsx`, `ui/settings-secrets.tsx`, `webui/app/screens/secrets/`, `webui/app/lib/secretRefs.ts` | `arch/tools.md`, `arch/integrations.md` |
| Addons (Office, SearXNG, Docker, Metavizier) | `core/metavizier/`, `core/agents/tools/metavizier/`, `core/integrations/` | `http/api/v1/agents/documents.rs`, `http/api/v1/integrations.rs` | `ui/integrations-addons.tsx`, `ui/settings-addons.tsx` | `arch/integrations.md`, `arch/tools.md` |

## Channels, WebUI & Voice

| Feature | Core | HTTP | WebUI | CLI / Arch |
|---|---|---|---|---|
| Home (greeting, faces, what waits, message box) | `core/service/overview.rs` | `http/api/v1/overview/` | `ui/home.tsx`, `webui/app/screens/home/`, `webui/app/lib/home.ts` | — |
| Chat, topics & conversations | `core/service/topics.rs`, `core/service/conversations.rs`, `core/storage/history.rs`, `core/storage/turn.rs`, `core/storage/conversation_pin.rs` | `http/topic.rs`, `http/api/v1/agents/conversations.rs`, `http/api/v1/rail.rs` | `ui/chat.tsx`, `ui/chat-read.tsx`, `ui/home.tsx` | `arch/webui.md`, `arch/sessions.md` |
| Reactions (people on replies, agents on messages) | `core/channels/reactions.rs`, `core/storage/reaction.rs`, `core/agents/tools/react.rs`, `core/agents/agent/system_prompt/reactions.rs` | `http/channel.rs` (`webui_reaction`) | `webui/app/screens/chat/Reactions.tsx`, `webui/app/screens/chat/MessageList.tsx`, `design/src/components/ReactionMark/` | `arch/tools.md` |
| Chat replies to words or files, unsent drafts | `core/schema/request.rs` (`shown_metadata`: the agent reads `replying_to`) | — | `webui/app/lib/references.ts`, `webui/app/screens/shared/references.tsx`, `webui/app/screens/chat/QuoteSelection.tsx`, `webui/app/stores/chatDrafts.ts` | — |
| Connections (Channels, MCP, Addons) | `core/integrations/`, `core/channels/`, `core/platform_links/` | `http/api/v1/integrations.rs`, `http/api/v1/install_integrations.rs`, `http/api/v1/connections.rs`, `http/api/v1/agents/integrations.rs`, `http/api/v1/agents/channel.rs`, `http/api/v1/agents/global_servers.rs` | `ui/integrations-channels.tsx`, `ui/integrations-channel.tsx`, `ui/integrations-mcp.tsx`, `ui/integrations-addons.tsx`, `ui/settings-channels.tsx`, `ui/settings-mcp.tsx`, `ui/connect.tsx` | `arch/integrations.md` |
| Live voice, TTS & STT | `core/live_voice/` (`session.rs`, `waiting.rs`, `engines.rs`), `core/agents_client.rs` (`transcribe`, `speak`), `core/tts/`, `core/stt/`, `core/local_models.rs` | `http/topic.rs` | `ui/chat.tsx`, `webui/app/lib/liveVoice/`, `webui/app/lib/messageExtras.ts`, `webui/app/screens/chat/useLiveVoice.ts`, `design/` `CallRow` | `arch/live-voice.md` |
| On-device speech (`local_speech: device`) | `core/speech.rs` (where it runs), `core/local_speech.rs`, `core/download.rs`, `core/config/mod.rs` (`LocalSpeech`) | `http/topic.rs`, `http/api/v1/utils.rs` (capabilities) | `webui/app/lib/speech/`, `webui/app/stores/speech.ts`, `webui/app/screens/chat/{useAgentVoice.ts,SpeechParts.tsx}`, `webui/app/screens/settings/OnDeviceSpeech.tsx`, `design/` `SpeechDownload`; app: `app/src-tauri/src/speech/` | `arch/live-voice.md` |
| Shared conversations | `core/service/conversations.rs` | `http/api/v1/shares.rs` | `ui/share.tsx`, `ui/settings-shares.tsx` | `arch/tools.md` |
| Notifications & inbox | `core/notifications/`, `core/storage/sqlite/notification.rs` | `http/inbox.rs`, `http/api/v1/notifications.rs` | `ui/home.tsx` | `arch/notifications.md` |
| Themes, backgrounds & appearance | — | — | `ui/settings-appearance.tsx`, `ui/settings-appearance-edit.tsx`, `webui/app/screens/appearance/BackgroundSection.tsx`, `webui/app/screens/shared/PageBackdrop.tsx`, `webui/app/stores/{appearance,background}.ts`, `webui/app/lib/clientTools/interface*.ts`, `design/src/components/Backdrop/` | `arch/webui.md` |
| Shortcuts & commands | — | — | `ui/settings-shortcuts.tsx`, `webui/app/lib/shortcuts/`, `webui/app/stores/{shortcuts,actions}.ts`, `webui/app/layouts/useAppActions.ts`, `design/src/components/ShortcutRow/` | `app/shortcut.rs` (global), `arch/webui.md` |

## Autonomy & Automation

| Feature | Core | HTTP | WebUI | CLI / Arch |
|---|---|---|---|---|
| Scheduled tasks | `core/scheduler/`, `core/storage/sqlite/task.rs`, `core/agents/tools/scheduler/` | `http/api/v1/agents/task.rs` | `ui/tasks.tsx`, `ui/task.tsx`, `ui/task-edit.tsx` | `arch/scheduler.md` |
| Triggers (webhooks & monitors) | `core/triggers/`, `core/storage/trigger.rs`, `core/agents/tools/triggers/` | `http/api/v1/agents/triggers.rs`, `http/api/v1/hooks.rs` | `ui/triggers.tsx`, `ui/trigger.tsx`, `ui/trigger-edit.tsx` | `arch/triggers.md` |
| Session cleanup | `core/cleanup/`, `core/service/cleanup.rs`, `core/storage/cleanup.rs` | `http/api/v1/cleanup.rs` | `ui/settings-cleanup.tsx` | `cli/cleanup.rs` |

## Providers & Media

| Feature | Core | HTTP | WebUI | CLI / Arch |
|---|---|---|---|---|
| LLM providers & catalogue | `core/llm/`, `core/catalogue/`, `core/provider_keys.rs`, `core/provider_migration.rs` | `http/api/v1/providers/`, `http/api/v1/catalogue.rs` | `ui/settings-providers.tsx`, `ui/settings-providers-add.tsx` | `arch/providers.md` |
| Thinking effort | `core/llm/effort.rs` | — | `webui/app/lib/effort.ts`, `design/src/components/EffortControl/` | `arch/providers.md` |
| Model per activity | `core/schema/agent.rs` (`Activities`, `RunChoice`), `core/agents/agent/mod.rs` | `http/api/v1/agents/` | `webui/app/screens/agents/settings/OtherActivities.tsx`, `webui/app/screens/chat/ModelOverridePicker.tsx` | `arch/agents.md` |
| Saved reasoning (thoughts) | `core/schema/history.rs`, `core/agents/steps.rs` | — | `webui/app/lib/trail.ts`, `webui/app/screens/chat/Trail.tsx` | `arch/agents.md` |
| Image generation | `core/image_generation/` | — | — | `arch/providers.md` |
| Offline `dummyplug` provider | `core/agents/agent/model/dummyplug.rs` | — | — | `dummyplug/` |

## Users, Security & Observability

| Feature | Core | HTTP | WebUI | CLI / Arch |
|---|---|---|---|---|
| Auth, users, roles & permissions | `core/auth/`, `core/access.rs`, `core/storage/user.rs` | `http/auth/`, `http/api/v1/auth.rs` | `ui/login.tsx`, `ui/onboarding.tsx`, `ui/layouts/AuthFrame.tsx` (every sign-in screen), `design/` `DotBoard`, `ui/settings-users.tsx`, `ui/settings-roles.tsx`, `ui/settings-role.tsx`, `ui/settings-api-keys.tsx` | `arch/desktop.md` |
| User profile: name, bio, notes for agents, avatar, "This is you" step | `core/service/profile.rs`, `core/service/profile_photo.rs`, `core/service/people.rs`, `core/storage/user.rs`, `core/agents/agent/system_prompt/person.rs` | `http/api/v1/auth.rs`, `http/api/v1/people.rs` | `ui/settings-profile.tsx`, `ui/welcome.tsx`, `webui/app/screens/welcome/ThisIsYou.tsx`, `webui/app/stores/people.ts`, `webui/app/screens/shared/PersonFace.tsx`, `design/` `AvatarEditor`, `ShuffleFace`, `Avatar`, `design/src/lib/face.ts` | `arch/agents.md`, `arch/webui.md` |
| Encryption at rest | `core/encryption/` | — | — | `arch/storage.md` |
| Usage, spend & overview | `core/usage/`, `core/service/overview.rs`, `core/storage/sqlite/usage.rs` | `http/api/v1/overview/` | `ui/usage.tsx`, `ui/screens/chat/MessageList.tsx` (a reply's cost) | `arch/observability.md` |
| Telemetry & tracing | `core/telemetry.rs`, `core/time.rs` | `http/health.rs` | — | `cli/telemetry_init.rs`, `arch/observability.md`, `arch/time.md` |

## Editions, Storage & Fleet

| Feature | Core | HTTP | WebUI | CLI / Desktop / Arch |
|---|---|---|---|---|
| Model collections & role model limits | `core/service/collections.rs`, `core/schema/collection.rs` | `http/api/v1/` | `ui/settings-collection.tsx`, `ui/settings-role.tsx`, `ui/screens/providers/RealModelPicker.tsx`, `ui/lib/collections.ts`, `design/` `CollectionModelEditor`, `CollectionMark` | `arch/providers.md` |
| SQLite / PostgreSQL & migrations | `core/storage/sql/`, `core/storage/sqlite/`, `core/storage/migrations/`, `core/recovery.rs` | — | — | `cli/storage.rs`, `arch/storage.md`, `arch/runtime.md` |
| Config & CLI server bootstrap | `core/config/`, `core/setup.rs`, `core/dependencies.rs` | `http/lib.rs`, `http/state.rs`, `http/embedded.rs` | — | `cli/run.rs`, `cli/server.rs`, `cli/onboard.rs`, `cli/shutdown.rs`, `cli/config_resolve.rs`, `arch/config.md` |
| Desktop app (Tauri) & browser | | `http/api/v1/` | `ui/app.tsx`, `ui/settings-desktop.tsx` | `app/desktop.rs`, `app/engine.rs`, `app/ipc.rs`, `app/web_access.rs`, `app/browser/`, `arch/desktop.md` |
| Apps (desktop only) | | | `ui/screens/apps/`, `ui/lib/apps/`, `ui/lib/clientTools/{apps,appTest}.ts`, `ui/stores/apps.ts`, `ui/kit/drive.ts` | `app/apps/`, `app/shell.rs`, `app/src-tauri/assets/app-guide.md`, `arch/apps.md` |
| New app from a description, driver-suggested name and icon | | | `ui/routes/new-app.tsx`, `ui/screens/apps/useFirstMessage.ts`, `ui/stores/appFirstMessage.ts` | `app/apps/{routes.rs,tools/stage.rs,commands.rs}` |
| App sidebar (the page describes it, Vizier draws it) | | | `ui/screens/apps/AppSidebarPane.tsx`, `ui/lib/apps/sidebar.ts`, `ui/stores/appSidebar.ts`, `ui/layouts/AppShell.tsx`, `ui/screens/shell/{ShellRail,MobileNavDrawer}.tsx`, `design/src/components/AppSidebar/`, `ui/kit/runtime.ts` | `app/apps/{frame.rs,tools/test.rs}`, `arch/apps.md` |
| App icon or picture | | | `ui/screens/apps/{NameAndIcon,AppLook}.tsx`, `design/src/components/IconPicker/`, `design/src/icons/apps.ts` | `app/apps/routes.rs`, `app/src-tauri/assets/app-icons.txt` (`scripts/app-icons.test.mjs`) |
| App duplicate, version lines, export before removing | | | `ui/screens/apps/{DuplicateApp,VersionHistory,RemoveApp}.tsx` | `app/apps/{bundle,routes,staged}.rs` |
| App export and import (`.vzapp`) | | | `ui/screens/apps/ExportApp.tsx`, `ui/routes/import-app.tsx`, `ui/stores/appImport.ts` | `app/apps/{bundle,staging,host}.rs`, `app/shell.rs` |
| Agent access (the app's switches for the browser and Companion) | `core/integrations/kinds/{web_browser,computer_use}.rs` (old addons) | | `ui/settings-agent-access.tsx`, `webui/app/stores/agentAccess.ts`, `webui/app/lib/integrations.ts` (`APP_FEATURE_KINDS`) | `app/agent_access.rs`, `app/settings.rs`, `arch/desktop.md` |
| Companion mode (the island, the agent on the person's screen) | | | `ui/routes/companion.tsx`, `ui/screens/companion/`, `ui/lib/companion.ts`, `ui/lib/clientTools/computer.ts`, `ui/stores/companion.ts`, `ui/screens/chat/useCompanionToggle.ts`, `design/src/components/Island/` | `app/companion/` (`steps.rs`: a list of steps, `find.rs`: a control by name, `changes.rs`: what changed), `arch/companion.md` |
| Remote mode (the app's tools on the person's other devices) | `core/agents/client/{host,connection,relay}.rs` | `http/topic.rs` | `ui/stores/remote.ts`, `ui/stores/ending.ts` (asks before it ends), `ui/screens/chat/useRemoteToggle.tsx`, `ui/lib/clientTools.ts` (`device`), `ui/lib/clientTools/running.ts`, `design/` `RemotePanel`, `HostLine` | `app/remote.rs`, `app/awake.rs`, `app/browser/cancel.rs`, `arch/desktop.md`, `arch/tools.md` |
| Project mode (a folder an agent works in, kept by the desktop app) | | | `ui/project.tsx`, `webui/app/screens/projects/`, `webui/app/lib/projects.ts`, `webui/app/stores/{projects,projectsLive,projectsMock,projectsSample}.ts`, `ui/lib/clientTools/project.ts`, `webui/app/lib/references.ts`, `design/src/components/{BrowserWindow,ContextMenu,ReviewTabs,SourceView,ActivityStrip,RequirementRow,DecisionRow,MockupCard,SettleCard,SpecOutline,IdTag,ApprovalCard,AnswerDock,SettingsCard,CommandRun,ReviewedCall,ProjectTree}/` | `app/projects/` (`host.rs`: a call and its question, `policy/`: what may run, `routes.rs`, `specs/`: what is read and proven, `frame.rs`: HTML files, `review.rs`: the `auto` preset's reviewer, which asks `core/service/action_review.rs` through `http/api/v1/agents/mod.rs`, `tools/`), `arch/projects.md` |
| Desktop client mode (accounts, servers, API version) | `core/transport/frames.rs` (socket frames) | `http/api_version.rs`, `crates/vizier-http/api.lock.json`, `http/api/v1/utils.rs` (capabilities) | `ui/screens/accounts/`, `ui/screens/desktop/FirstRun.tsx`, `ui/stores/accounts.ts`, `ui/layouts/AuthFrame.tsx` | `app/accounts.rs`, `app/sessions.rs`, `app/local_inbox.rs`, `app/backend/`, `arch/desktop.md` |
| Fleet cluster & bus | `core/transport/`, `core/server_role.rs` | — | — | `crates/vizier-fleet/`, `crates/vizier-schema/`, `crates/vizier-bus-nats/`, `crates/vizier-bus-vizier/`, `cli/fleet.rs`, `cli/roles.rs`, `cli/bus.rs`, `arch/runtime.md` |

- Model collections and role model limits — `docs/src/configuration/providers.md`, `docs/src/configuration/sharing.md`, `docs/architecture/providers.md`.