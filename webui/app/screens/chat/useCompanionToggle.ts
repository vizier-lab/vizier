import type { ComposerCompanion } from '@vizier/design'
import { isDesktop } from '../../api/transport'
import { isInIsland } from '../../lib/companion'
import { useCompanion } from '../../stores/companion'

/**
 * The message box's button that moves the conversation into the companion island, and back. Only the
 * desktop app has one. It is there while Companion is off too: the island offers to turn it on.
 */
export function useCompanionToggle(agentId: string, topicId?: string): ComposerCompanion | undefined {
    const on = useCompanion((s) => !!topicId && isInIsland(s.status, agentId, topicId))
    if (!isDesktop || !topicId) return undefined
    return { on, onToggle: () => void useCompanion.getState().toggle(agentId, topicId) }
}
