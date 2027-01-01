import { type RouteConfig, index, layout, route } from '@react-router/dev/routes'

export default [
    // Public
    layout('layouts/AuthLayout.tsx', [
        route('login', 'routes/login.tsx'),
        route('onboarding', 'routes/onboarding.tsx'),
    ]),

    // Public, read only: a shared conversation. No sign-in gate, no app shell.
    layout('layouts/ShareLayout.tsx', [route('share/:shareId', 'routes/share.tsx')]),

    // The link `/connect` sends on Discord and Telegram. It handles signing in itself, because the
    // code in its address has to survive the trip to the login page.
    route('connect', 'routes/connect.tsx'),

    // The desktop app's companion island: a window of its own, without the app shell.
    route('companion', 'routes/companion.tsx'),

    // Signed in
    layout('layouts/RequireAuth.tsx', [
        // Once, for an account that is new; outside the app shell.
        route('welcome', 'routes/welcome.tsx'),
        layout('layouts/AppShell.tsx', [
            index('routes/home.tsx'),
            route('agents/new', 'routes/agent-new.tsx'),
            route('agents/import', 'routes/agent-import.tsx'),
            route('import-app', 'routes/import-app.tsx'),
            route('new-app', 'routes/new-app.tsx'),

            // An agent app, on one of its conversations.
            route('apps/:appId', 'routes/app.tsx', { id: 'app-latest' }),
            route('apps/:appId/:topicId', 'routes/app.tsx', { id: 'app' }),

            route(':agentId/chat', 'routes/chat.tsx', { id: 'chat-latest' }),
            route(':agentId/chat/read', 'routes/chat-read.tsx'),
            route(':agentId/chat/:topicId', 'routes/chat.tsx', { id: 'chat-topic' }),
            // A project's workspace, on one of its conversations.
            route(':agentId/projects/:projectId', 'routes/project.tsx', { id: 'project-latest' }),
            route(':agentId/projects/:projectId/:topicId', 'routes/project.tsx', { id: 'project' }),
            // One route for all three addresses (all bundles, a bundle, a document), so moving
            // between them keeps the explorer mounted instead of rebuilding its tree.
            route(':agentId/memory/*', 'routes/memory.tsx', { id: 'memory' }),
            route(':agentId/artifacts', 'routes/artifacts.tsx'),
            route(':agentId/tasks', 'routes/tasks.tsx'),
            route(':agentId/tasks/:slug', 'routes/task.tsx'),
            route(':agentId/tasks/:slug/edit', 'routes/task-edit.tsx'),
            route(':agentId/triggers', 'routes/triggers.tsx'),
            route(':agentId/triggers/:slug', 'routes/trigger.tsx'),
            route(':agentId/triggers/:slug/edit', 'routes/trigger-edit.tsx'),
            route(':agentId/skills', 'routes/skills.tsx'),
            route(':agentId/skills/:slug', 'routes/skill.tsx'),
            route(':agentId/skills/:slug/edit', 'routes/skill-edit.tsx'),
            route(':agentId/functions', 'routes/functions.tsx'),
            route(':agentId/functions/:name', 'routes/function.tsx'),
            route(':agentId/functions/:name/edit', 'routes/function-edit.tsx'),
            route(':agentId/learning', 'routes/agent-learning.tsx'),
            route(':agentId/dream', 'routes/redirect-agent-dream.tsx'),
            route(':agentId/usage', 'routes/usage.tsx'),
            route(':agentId/secrets', 'routes/secrets.tsx'),
            route(':agentId/config', 'routes/agent-config.tsx'),
            route(':agentId/export', 'routes/agent-export.tsx'),
            // Connections: Channels, Addons and MCP as tabs of one page, each tab its own address.
            route(':agentId/connections', 'routes/redirect-connections.tsx', { id: 'connections' }),
            route(':agentId/connections/channels', 'routes/integrations-channels.tsx'),
            route(':agentId/connections/channels/:kind', 'routes/integrations-channel.tsx'),
            route(':agentId/connections/addons', 'routes/integrations-addons.tsx'),
            route(':agentId/connections/mcp', 'routes/integrations-mcp.tsx'),
            // The tabs' addresses before they were one page; older links and bookmarks still name them.
            route(':agentId/integrations/*', 'routes/redirect-connections.tsx', { id: 'integrations-legacy' }),
            route(':agentId/settings', 'routes/redirect-agent-settings.tsx'),
            // The phone's way into an agent's pages; a wide screen goes to config.
            route(':agentId/details', 'routes/agent-details.tsx'),

            layout('layouts/SettingsLayout.tsx', [
                route('settings', 'routes/redirect-settings.tsx'),
                route('settings/profile', 'routes/settings-profile.tsx'),
                route('settings/appearance', 'routes/settings-appearance.tsx'),
                route('settings/appearance/:schemeId', 'routes/settings-appearance-edit.tsx'),
                route('settings/shortcuts', 'routes/settings-shortcuts.tsx'),
                route('settings/password', 'routes/redirect-password.tsx'),
                route('settings/desktop', 'routes/settings-desktop.tsx'),
                route('settings/agent-access', 'routes/settings-agent-access.tsx'),
                route('settings/cleanup', 'routes/settings-cleanup.tsx'),
                route('settings/api-keys', 'routes/settings-api-keys.tsx'),
                route('settings/agent-changes', 'routes/settings-agent-changes.tsx'),
                route('settings/shares', 'routes/settings-shares.tsx'),
                route('settings/providers', 'routes/settings-providers.tsx'),
                route('settings/providers/add', 'routes/settings-providers-add.tsx'),
                route('settings/collections/:collectionId', 'routes/settings-collection.tsx'),
                route('settings/channels', 'routes/settings-channels.tsx'),
                route('settings/addons', 'routes/settings-addons.tsx'),
                route('settings/mcp', 'routes/settings-mcp.tsx'),
                route('settings/secrets', 'routes/settings-secrets.tsx'),
                route('settings/users', 'routes/settings-users.tsx'),
                route('settings/roles', 'routes/settings-roles.tsx'),
                route('settings/roles/:roleId', 'routes/settings-role.tsx'),
            ]),

            route('*', 'routes/redirect-unknown.tsx'),
        ]),
    ]),
] satisfies RouteConfig
