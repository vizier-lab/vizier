import type { IconName } from '@vizier/design'
import type { Agent } from '../../api/endpoints/agents'
import { allows, canManageTasks } from '../../lib/access'
import { matchesAll } from './match'

export type CommandId = 'new-chat' | 'new-chat-with' | 'new-schedule' | 'create-agent' | 'import-agent' | 'create-api-key' | 'switch-theme'

export type Command = { id: CommandId; title: string; icon: IconName }

/**
 * What can be run from the search, narrowed by the words: only what the role allows, and the
 * current agent's own commands only where there is one.
 */
export function commandList(options: {
    words: string[]
    /** The agent search was opened in. */
    current?: Agent
    agents: Agent[]
    can: (permission: string) => boolean
    canSwitchTheme: boolean
}): Command[] {
    const { words, current, agents, can, canSwitchTheme } = options
    const offered: (Command | false | undefined)[] = [
        current && allows(current, 'chat') && { id: 'new-chat', title: `New chat with ${current.name}`, icon: 'chat-plus' },
        agents.some((a) => allows(a, 'chat')) && { id: 'new-chat-with', title: 'New chat with…', icon: 'chat-plus' },
        current && canManageTasks(current) && { id: 'new-schedule', title: `New schedule for ${current.name}`, icon: 'calendar' },
        can('agents:create') && { id: 'create-agent', title: 'Create agent', icon: 'plus' },
        can('agents:create') && { id: 'import-agent', title: 'Import agent', icon: 'upload' },
        can('settings:api_keys') && { id: 'create-api-key', title: 'Create API key', icon: 'key' },
        canSwitchTheme && { id: 'switch-theme', title: 'Switch theme', icon: 'theme' },
    ]
    return offered.filter((c): c is Command => !!c && matchesAll(words, c.title))
}
