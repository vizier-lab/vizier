// The app's page in its panel: the running version, with the app abilities (spec 071 FR-010).
// Its host is the one agent pages use; only the ticket and the database are the app's.

import { useMemo } from 'react'
import { appChannel, type AppDetail } from '../../api/endpoints/apps'
import { useApps } from '../../stores/apps'
import { useTurns } from '../../stores/turns'
import { PausedPage, usePaused } from '../chat/client/PausedPage'
import { SandboxedPage } from '../chat/client/SandboxedPage'
import { appHost } from '../chat/client/appHost'
import { fileAsDataUrl } from '../chat/UiPages'

export function AppPage({ app, topicId }: { app: AppDetail; topicId: string }) {
    const version = app.current_version
    const agentId = app.driver?.agent_id ?? ''
    const [paused, run] = usePaused(app.id, version)
    const state = useApps((s) => s.pageStates[app.id]?.state)
    const host = useMemo(() => appHost(app.id), [app.id])

    if (paused) return <PausedPage onRun={run} />
    return (
        <SandboxedPage
            key={`${app.id}:${version}`}
            fill
            app={host}
            agentId={agentId}
            topicId={topicId}
            channel={appChannel(app.id)}
            pageId={app.id}
            version={version}
            title={app.name}
            state={state}
            onSaveState={(value) => useTurns.getState().savePageState(agentId, topicId, app.id, value)}
            onSend={
                app.driver
                    ? (text, data) =>
                          useTurns.getState().clientEvent(agentId, topicId, text, data, undefined, { page_id: app.id, version })
                    : undefined
            }
            resolveFile={(name) => fileAsDataUrl(agentId, topicId, name)}
        />
    )
}
