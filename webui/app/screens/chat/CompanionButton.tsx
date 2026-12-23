import { IconButton, Tooltip } from '@vizier/design'
import { useEffect, useState } from 'react'
import { isDesktop, transport } from '../../api/transport'
import { COMPUTER_ADDON } from '../../lib/clientTools/computer'
import { useAddons } from '../../lib/clientTools/addons'
import { isInIsland, keysText } from '../../lib/companion'
import { useCompanion } from '../../stores/companion'

/**
 * Moves the conversation into the companion island, and back. Only the desktop app can, and only
 * for an agent with the Computer connection.
 */
export function CompanionButton({ agentId, topicId }: { agentId: string; topicId: string }) {
    const able = useAddons((s) => !!s.byAgent[agentId]?.has(COMPUTER_ADDON))
    const on = useCompanion((s) => isInIsland(s.status, agentId, topicId))
    const [keys, setKeys] = useState<string>()
    const shown = isDesktop && (able || on)
    useEffect(() => {
        if (!shown) return
        void transport.desktop?.companion.shortcut().then(
            (s) => setKeys(s.working ? keysText(s.keys) : undefined),
            () => {}
        )
    }, [shown])
    if (!shown) return null
    return (
        <Tooltip label={on ? 'End companion mode' : 'Companion mode'} shortcut={on ? undefined : keys} side="bottom">
            <IconButton
                variant="ghost"
                icon="companion"
                aria-label={on ? 'End companion mode' : 'Companion mode'}
                aria-pressed={on}
                className={on ? 'text-live hover:text-live' : undefined}
                onClick={() => void useCompanion.getState().toggle(agentId, topicId)}
            />
        </Tooltip>
    )
}
