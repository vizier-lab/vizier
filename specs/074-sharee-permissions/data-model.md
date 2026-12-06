# Data Model: Sharee Permissions and Simpler Roles

## RolePermission (role catalogue)

`AVAILABLE_PERMISSIONS` in `storage/user.rs` becomes exactly these 15 strings, in this order:

| Group | Permission |
|---|---|
| Admin | `users:manage`, `roles:manage`, `settings:providers`, `agents:view_all`, `agents:manage_all` |
| Basics | `agents:create`, `settings:api_keys`, `settings:password` |
| Feature limits | `agents:secrets`, `agents:integrations`, `agents:functions`, `agents:public_webhooks`, `agents:shell`, `agents:model_override`, `agents:share_conversations` |

`Role` keeps its shape (`role_id`, `name`, `permissions: Vec<String>`, `is_system`, `created_at`); only the vocabulary changes.

**Validation**:
- Every saved permission is in the catalogue.
- A retired name is refused with its replacement, except `agents:shell_config`, which is stored as `agents:shell`.

## ShareGrant

A closed enum, serialized as these strings:

| Grant | Serialized |
|---|---|
| Chat | `chat` |
| MemoryRead | `memory:read` |
| MemoryWrite | `memory:write` |
| ArtifactsRead | `artifacts:read` |
| ArtifactsManage | `artifacts:manage` |
| TasksRead | `tasks:read` |
| TasksManage | `tasks:manage` |
| PlatformChats | `platform_chats` |
| ShareConversations | `share_conversations` |
| ModelOverride | `model_override` |

An unknown grant string in stored data is skipped with a warning, never an error. A request carrying one is refused.

## Preset

A named, fixed set of grants. It is never stored: a share stores its grants, and the preset is derived by equality.

| Preset | Grants |
|---|---|
| `chat` | chat |
| `collaborator` | chat, memory:read, artifacts:read, tasks:read |
| `full` | all ten |

A share whose grants match no preset reads as `custom`. The v1 UI cannot make one, but the API and stored data allow it.

## Share (replaces the element type of `AgentConfig.shared_to`)

```text
Share {
  user_id: String,
  grants:  BTreeSet<ShareGrant>   // always contains Chat
}
```

- **Lives in**: `AgentConfig.shared_to: Vec<Share>`, serialized inside the agent row on both backends.
- **Lenient read**: an element that is a bare string `"<user_id>"` reads as `Share { user_id, grants: {Chat} }`. Tracked in #82.
- **Invariants**:
  - At most one share per `user_id`.
  - `user_id` is never the agent's `owner_id`.
  - `Chat` is always present: a write without it adds it.
  - A share for a user who no longer exists grants nothing, and is removed when the user is deleted.
- **Lifecycle**: the owner or an `agents:manage_all` holder creates it at a preset, may change it to another preset, and removes it. Every change applies from the sharee's next request, because access is decided per request from the stored config.

## AgentAction (engine-internal, not stored)

| Action | Grant needed by a sharee | Feature limit | A `view_all` read |
|---|---|---|---|
| Chat (see the agent, talk, own conversations, consult it) | chat | — | ✓ |
| ReadMemory (memory, CORE, skills) | memory:read | — | ✓ |
| WriteMemory | memory:write | — | |
| ReadArtifacts | artifacts:read | — | ✓ |
| ManageArtifacts | artifacts:manage | — | |
| ReadTasks (tasks, triggers, events, runs) | tasks:read | — | ✓ |
| ManageTasks | tasks:manage | — | |
| OpenPublicWebhook | tasks:manage | `agents:public_webhooks` | |
| ReadPlatformChats | platform_chats | — | |
| ShareConversation | share_conversations | `agents:share_conversations` | |
| OverrideModel | model_override | `agents:model_override` | |
| ViewConfig (without secrets) | never | — | ✓ |
| EditConfig (includes seeing consultations) | never | — | |
| Delete | never | — | |
| ManageSharing | never | — | |
| Secrets | never | `agents:secrets` | |
| Integrations | never | `agents:integrations` | |
| Functions | never | `agents:functions` | |
| Shell | never | `agents:shell` | |

Seeing a function's or an integration's existence on an agent stays at `Chat`, as it is today. Only managing them needs the never-shareable action.

## AgentAccess (response field)

```text
AgentAccess {
  level:   "owner" | "admin" | "viewer" | "chat" | "collaborator" | "full" | "custom",
  actions: [AgentAction]   // snake_case names, everything the caller may do now
}
```

This is computed per caller on agent summary and detail responses.

When more than one path applies, `level` takes the first match in this order: owner, admin (`manage_all`), then a share's preset, then viewer (`view_all`). `actions` is the union of every path, so it may hold more than the level's name implies.

## Migration state

There is one marker key, `migration.role_permissions_v1`, stored the same way as `migration.drop_workspaces_v1`. Shares need no marker, because the lenient read handles them.
