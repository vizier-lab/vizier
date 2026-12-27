import { newTopicId } from '../lib/newTopic'
import { EmptyState } from '@vizier/design'
import { useCallback, useEffect, useRef } from 'react'
import { useNavigate, useParams } from 'react-router'
import { AppView } from '../screens/apps/AppView'
import { useApps } from '../stores/apps'
import { useCapabilities } from '../stores/capabilities'

/** One of the person's apps, on one of its conversations. */
export default function AppRoute() {
    const { appId = '', topicId } = useParams()
    const navigate = useNavigate()
    const apps = useCapabilities((s) => s.apps)
    const known = useCapabilities((s) => s.loaded)
    const app = useApps((s) => s.details[appId])
    const missing = useApps((s) => s.missing[appId])
    const load = useApps((s) => s.load)

    useEffect(() => {
        if (apps) void load(appId)
    }, [apps, appId, load])

    // No conversation in the address: the app reopens where it was left, else on a new one.
    const lastTopic = app?.conversations.last_topic
    useEffect(() => {
        if (!topicId && lastTopic !== undefined) navigate(`/apps/${appId}/${lastTopic || newTopicId()}`, { replace: true })
    }, [appId, topicId, lastTopic, navigate])

    const loaded = !!app
    useEffect(() => {
        const held = useApps.getState().details[appId]
        if (!loaded || !topicId || !held?.driver || held.conversations.last_topic === topicId) return
        void useApps
            .getState()
            .update(appId, { last_topic: topicId, agent_id: held?.driver?.agent_id })
            .catch(() => {
                /* the app reopens on the one before: nothing to say */
            })
    }, [appId, topicId, loaded])

    // Another driver, chosen here or anywhere: the app moves to that agent's conversation, and
    // the old one stays with the agent it was held with.
    const driverId = app ? (app.driver?.agent_id ?? null) : undefined
    const seen = useRef<{ appId: string; driver: string | null }>(null)
    useEffect(() => {
        if (driverId === undefined) return
        const before = seen.current
        seen.current = { appId, driver: driverId }
        if (before && before.appId === appId && before.driver !== driverId)
            navigate(`/apps/${appId}/${lastTopic || newTopicId()}`, { replace: true })
    }, [appId, driverId, lastTopic, navigate])

    const open = useCallback((next: string) => navigate(`/apps/${appId}/${next}`), [appId, navigate])

    if (known && !apps)
        return (
            <div className="grid flex-1 place-items-center">
                <EmptyState icon="app-window" title="Apps aren't available here" message="Apps run in the Vizier desktop app." />
            </div>
        )
    if (missing && !app)
        return (
            <div className="grid flex-1 place-items-center">
                <EmptyState kind="error" title="This app isn't here" message="It was removed, or it belongs to someone else." />
            </div>
        )
    if (!app || !topicId) return <div aria-busy="true" className="flex-1" />
    return <AppView key={appId} app={app} topicId={topicId} onNavigate={open} />
}
