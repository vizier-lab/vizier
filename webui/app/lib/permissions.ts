/** How the permissions a role can hold read to a person, grouped as the Roles page shows them. */
export const PERMISSION_GROUPS: { title: string; description: string; items: { permission: string; label: string }[] }[] = [
    {
        title: 'Admin',
        description: 'Running the install',
        items: [
            { permission: 'users:manage', label: 'Manage people' },
            { permission: 'roles:manage', label: 'Manage roles' },
            { permission: 'settings:providers', label: 'Set up model providers' },
            { permission: 'settings:integrations', label: 'Set up what every agent may use, including MCP servers that run commands on the machine running Vizier' },
            { permission: 'agents:view_all', label: 'See every agent' },
            { permission: 'agents:manage_all', label: 'Manage every agent as its owner' },
        ],
    },
    {
        title: 'Basics',
        description: 'Their own account',
        items: [
            { permission: 'agents:create', label: 'Create agents' },
            { permission: 'settings:api_keys', label: 'Make API keys' },
            { permission: 'settings:password', label: 'Change their password' },
        ],
    },
    {
        title: 'Feature limits',
        description: 'Off means not even on their own agents',
        items: [
            { permission: 'agents:secrets', label: 'Agent secrets' },
            { permission: 'agents:integrations', label: 'Integrations: bots, addons, MCP servers' },
            { permission: 'agents:functions', label: 'Edit functions' },
            { permission: 'agents:public_webhooks', label: 'Open public webhooks' },
            { permission: 'agents:shell', label: 'Give an agent a shell' },
            { permission: 'metavizier', label: 'Metavizier: have an agent create and manage agents' },
            { permission: 'agents:model_override', label: 'Choose a model per message' },
            { permission: 'agents:share_conversations', label: 'Share conversations' },
        ],
    },
]

/** The group a permission not in the table above lands in, with its name as its label. */
export function groupsFor(available: string[]) {
    const known = new Set(PERMISSION_GROUPS.flatMap((g) => g.items.map((i) => i.permission)))
    const extra = available.filter((p) => !known.has(p))
    const groups = PERMISSION_GROUPS.map((g) => ({ ...g, items: g.items.filter((i) => available.includes(i.permission)) })).filter((g) => g.items.length)
    return extra.length ? [...groups, { title: 'Other', description: 'Not known to this WebUI', items: extra.map((permission) => ({ permission, label: permission })) }] : groups
}

/** "all permissions", "4 permissions", "1 permission". */
export function permissionCount(n: number, total: number): string {
    return n >= total && total > 0 ? 'all permissions' : `${n} permission${n === 1 ? '' : 's'}`
}
