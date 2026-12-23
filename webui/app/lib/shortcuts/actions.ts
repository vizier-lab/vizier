import type { IconName } from '@vizier/design'

type Shape = {
    id: string
    group: 'vizier' | 'agent' | 'chat' | 'editing' | 'global'
    /** Its name on the Shortcuts page, and in search where nothing more exact is given. */
    title: string
    detail?: string
    /** The keys it starts with. */
    keys?: string
    /** Listed among search's commands, with this icon. */
    icon?: IconName
    /** Only the desktop app has it. */
    desktop?: boolean
    /** Steps through something: goes on while the keys are held, and leaves them to a text field. */
    steps?: boolean
}

/**
 * Everything that can be run from anywhere, once: search's commands, the shortcuts and the
 * Shortcuts page all read this list, in this order. What each one does is offered by the screen
 * that can do it (`useAction`).
 */
const LIST = [
    { id: 'search', group: 'vizier', title: 'Search', keys: 'mod+k' },
    { id: 'new-chat-with', group: 'vizier', title: 'New chat with…', detail: 'Pick an agent', icon: 'chat-plus' },
    { id: 'create-agent', group: 'vizier', title: 'Create agent', icon: 'plus' },
    { id: 'import-agent', group: 'vizier', title: 'Import agent', icon: 'upload' },
    { id: 'new-app', group: 'vizier', title: 'New app', icon: 'layout', desktop: true },
    { id: 'open-companion', group: 'global', title: 'Open Companion', icon: 'companion', desktop: true },
    { id: 'toggle-sidebar', group: 'vizier', title: 'Hide or show the sidebar', keys: 'mod+b', icon: 'sidebar-collapse' },
    { id: 'mark-read', group: 'vizier', title: 'Mark all notifications as read', icon: 'bell' },
    { id: 'switch-theme', group: 'vizier', title: 'Switch theme', icon: 'theme' },
    { id: 'open-settings', group: 'vizier', title: 'Open Settings', keys: 'mod+,' },
    { id: 'see-shortcuts', group: 'vizier', title: 'See shortcuts', detail: 'Opens this page', keys: 'mod+/' },
    { id: 'create-api-key', group: 'vizier', title: 'Create API key', icon: 'key' },

    { id: 'new-chat', group: 'agent', title: 'New chat', keys: 'mod+shift+o', icon: 'chat-plus' },
    { id: 'new-schedule', group: 'agent', title: 'New schedule', icon: 'calendar' },
    { id: 'new-trigger', group: 'agent', title: 'New trigger', icon: 'radio' },
    { id: 'new-skill', group: 'agent', title: 'New skill', icon: 'skills' },
    { id: 'export-agent', group: 'agent', title: 'Export agent', icon: 'download' },

    { id: 'stop', group: 'chat', title: 'Stop the reply', detail: 'When nothing else is open', icon: 'square', keys: 'escape' },
    { id: 'previous-prompt', group: 'chat', title: 'Previous prompt', keys: 'alt+arrowup', steps: true },
    { id: 'next-prompt', group: 'chat', title: 'Next prompt', keys: 'alt+arrowdown', steps: true },
    { id: 'pin', group: 'chat', title: 'Pin or unpin', icon: 'pin' },
    { id: 'share', group: 'chat', title: 'Share', icon: 'link' },
    { id: 'side-question', group: 'chat', title: 'Ask a side question', icon: 'chat' },
    { id: 'checkpoint', group: 'chat', title: 'Start a checkpoint', icon: 'flag' },
    { id: 'delete-chat', group: 'chat', title: 'Delete', detail: 'Asks first', icon: 'trash' },

    { id: 'save', group: 'editing', title: 'Save', detail: 'In memory, skills and schedules', keys: 'mod+s' },
] as const satisfies readonly Shape[]

export type ActionId = (typeof LIST)[number]['id']
export type Action = Shape & { id: ActionId }
export const ACTIONS: readonly Action[] = LIST

const BY_ID = new Map(ACTIONS.map((a) => [a.id, a]))
export const actionOf = (id: ActionId): Action => BY_ID.get(id)!

/** Keys the message box and every dialog rely on. */
export const FIXED: readonly { title: string; detail?: string; keys: string }[] = [
    { title: 'Send', keys: 'enter' },
    { title: 'New line', keys: 'shift+enter' },
    { title: 'Send after this reply', detail: 'While the agent is working', keys: 'mod+enter' },
    { title: 'Close or cancel', keys: 'escape' },
]

/** The Shortcuts page's sections, in order. */
export const GROUPS: readonly { group: Action['group']; title: string; description?: string }[] = [
    { group: 'vizier', title: 'Vizier', description: 'Anywhere in Vizier.' },
    { group: 'agent', title: 'This agent', description: 'With an agent open.' },
    { group: 'chat', title: 'This conversation', description: 'With a chat open.' },
    { group: 'editing', title: 'Editing' },
    { group: 'global', title: 'Global', description: 'Works in other programs too, while Vizier is running.' },
]
