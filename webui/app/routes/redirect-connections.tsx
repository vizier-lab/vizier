import { Navigate, useLocation, useParams } from 'react-router'

const TABS = ['channels', 'addons', 'mcp']

/**
 * `/:agentId/connections` opens its first tab, and the old `/:agentId/integrations/<tab>`
 * addresses open the same tab of the Connections page.
 */
export default function RedirectConnections() {
    const { agentId, '*': rest = '' } = useParams()
    const { search, hash } = useLocation()
    const tab = TABS.find((t) => rest === t || rest.startsWith(`${t}/`)) ?? 'channels'
    return <Navigate to={`/${agentId}/connections/${tab}${search}${hash}`} replace />
}
