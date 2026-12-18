import { Navigate, useLocation, useParams } from 'react-router'

/** The Dreams page became the Learning page; older links and notifications still name it. */
export default function RedirectAgentDream() {
    const { agentId } = useParams()
    const { search } = useLocation()
    return <Navigate to={`/${agentId}/learning${search}`} replace />
}
