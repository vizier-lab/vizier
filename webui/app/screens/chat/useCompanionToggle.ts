import type { ComposerCompanion } from '@vizier/design'
import { isDesktop } from '../../api/transport'
import { useAddons } from '../../lib/clientTools/addons'
import { COMPUTER_ADDON } from '../../lib/clientTools/computer'
import { isInIsland } from '../../lib/companion'
import { useCompanion } from '../../stores/companion'

/**
 * The message box's button that moves the conversation into the companion island, and back. Only the
 * desktop app has one, and only for an agent with the Companion connection.
 */
export function useCompanionToggle(agentId: string, topicId?: string): ComposerCompanion | undefined {
    const able = useAddons((s) => !!s.byAgent[agentId]?.has(COMPUTER_ADDON))
    const on = useCompanion((s) => !!topicId && isInIsland(s.status, agentId, topicId))
    if (!isDesktop || !topicId || !(able || on)) return undefined
    return { on, onToggle: () => void useCompanion.getState().toggle(agentId, topicId) }
}
