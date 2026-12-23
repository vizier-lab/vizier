import type { IconName } from '@vizier/design'
import { ACTIONS, type Action, type ActionId } from '../../lib/shortcuts/actions'
import type { Offer } from '../../stores/actions'
import { matchesAll } from './match'

export type Command = { id: ActionId; title: string; detail?: string; icon: IconName; run: () => void }

/** The chat first, then its agent, then the rest: the nearest things on top. */
const ORDER: Action['group'][][] = [['chat'], ['agent'], ['vizier', 'global']]

/**
 * What can be run from the search now, grouped and narrowed by the words. Only what some screen
 * offers is here, so what the role or the page doesn't allow is simply left out.
 */
export function commandGroups(words: string[], offer: (id: ActionId) => Offer | undefined, agentName?: string): { label: string; commands: Command[] }[] {
    const labels = ['This conversation', agentName ?? 'This agent', 'Vizier']
    return ORDER.map((groups, i) => ({
        label: labels[i],
        commands: ACTIONS.flatMap((action): Command[] => {
            const now = action.icon && groups.includes(action.group) ? offer(action.id) : undefined
            if (!now || !action.icon) return []
            const command = { id: action.id, title: now.title ?? action.title, detail: now.detail, icon: action.icon, run: now.run }
            return matchesAll(words, command.title, command.detail) ? [command] : []
        }),
    })).filter((g) => g.commands.length)
}
