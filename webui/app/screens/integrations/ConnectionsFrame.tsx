import { CONNECTIONS_TABS, FilterTabs, type ConnectionsTab } from '@vizier/design'
import type { ReactNode } from 'react'
import { useNavigate, useParams } from 'react-router'
import { PageFrame } from '../shared/PageFrame'

/**
 * The Connections page: one title, the tabs for Channels, Addons and MCP under it, and the open
 * tab's own page below. Each tab brings the buttons for its page box.
 */
export function ConnectionsFrame({ tab, only, actions, children }: { tab: ConnectionsTab; /** The other tabs aren't this person's to open. */ only?: boolean; actions?: ReactNode; children: ReactNode }) {
    const { agentId = '' } = useParams()
    const navigate = useNavigate()
    return (
        <PageFrame title="Connections" width="column" actions={actions}>
            {!only && (
                <FilterTabs
                    aria-label="Connections"
                    className="mb-16 self-start"
                    options={CONNECTIONS_TABS.map((t) => ({ value: t.tab, label: t.label }))}
                    value={tab}
                    onChange={(t) => navigate(`/${agentId}/connections/${t}`)}
                />
            )}
            {children}
        </PageFrame>
    )
}
