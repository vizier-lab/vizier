type Permission = { permission: string; label: string; detail?: string }
type PermissionGroup = { title: string; description: string; items: Permission[] }

/** How the permissions a role can hold read to a person, grouped as a role's page shows them. */
export const PERMISSION_GROUPS: PermissionGroup[] = [
    {
        title: 'Admin',
        description: 'Running the install.',
        items: [
            { permission: 'users:manage', label: 'Manage people' },
            { permission: 'roles:manage', label: 'Manage roles' },
            { permission: 'settings:providers', label: 'Set up model providers' },
            { permission: 'settings:integrations', label: 'Set up what every agent may use', detail: 'Can run commands on the server' },
            { permission: 'settings:secrets', label: 'Manage global secrets', detail: 'Credentials that global MCP servers use' },
            { permission: 'settings:plugins', label: 'Install plugins', detail: 'Can run any program on the server' },
            { permission: 'settings:cleanup', label: 'Clean up old conversations and files', detail: 'Deletes everyone’s conversations' },
            { permission: 'agents:view_all', label: 'See every agent' },
            { permission: 'agents:manage_all', label: 'Manage every agent as its owner' },
        ],
    },
    {
        title: 'Basics',
        description: 'Their own account.',
        items: [
            { permission: 'agents:create', label: 'Create agents' },
            { permission: 'settings:api_keys', label: 'Make API keys' },
            { permission: 'settings:password', label: 'Change their password' },
        ],
    },
    {
        title: 'Feature limits',
        description: 'Off means not even on their own agents.',
        items: [
            { permission: 'agents:secrets', label: 'Agent secrets' },
            { permission: 'agents:integrations', label: 'Connections', detail: 'Bots, addons, MCP servers' },
            { permission: 'agents:functions', label: 'Edit functions' },
            { permission: 'agents:public_webhooks', label: 'Open public webhooks' },
            { permission: 'agents:shell', label: 'Give an agent a shell' },
            { permission: 'metavizier', label: 'Metavizier', detail: 'An agent that creates and manages agents' },
            { permission: 'agents:model_override', label: 'Choose a model per message' },
            { permission: 'agents:share_conversations', label: 'Share conversations' },
        ],
    },
]

/** The group a permission not in the table above lands in, with its name as its label. */
export function groupsFor(available: string[]): PermissionGroup[] {
    const known = new Set(PERMISSION_GROUPS.flatMap((g) => g.items.map((i) => i.permission)))
    const extra = available.filter((p) => !known.has(p))
    const groups = PERMISSION_GROUPS.map((g) => ({ ...g, items: g.items.filter((i) => available.includes(i.permission)) })).filter((g) => g.items.length)
    return extra.length ? [...groups, { title: 'Other', description: 'Not known to this WebUI.', items: extra.map((permission) => ({ permission, label: permission })) }] : groups
}

/** "4 permissions", "1 permission". */
export const permissionCount = (n: number): string => `${n} permission${n === 1 ? '' : 's'}`

/** "3 people", "1 person", "No one". */
export const peopleCount = (n: number): string => (n === 0 ? 'No one' : n === 1 ? '1 person' : `${n} people`)
