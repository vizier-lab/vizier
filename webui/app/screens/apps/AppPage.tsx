// The app's page in its panel: the running version, with the app abilities.
// Its host is the one agent pages use; only the ticket and the database are the app's.

import { useMemo } from 'react'
import { appChannel, appFileContent, appFiles, type AppDetail } from '../../api/endpoints/apps'
import { useApps } from '../../stores/apps'
import { useNotifications } from '../../stores/notifications'
import { useTurns } from '../../stores/turns'
import { PausedPage, usePaused } from '../chat/client/PausedPage'
import { SandboxedPage } from '../chat/client/SandboxedPage'
import { appHost } from '../chat/client/appHost'
import { fileAsDataUrl } from '../chat/UiPages'

async function appFileAsDataUrl(appId: string, agentId: string, topicId: string, name: string): Promise<string> {
    const own = ((await appFiles(appId, topicId)) ?? []).find((f) => f.scope === 'app' && (f.id === name || f.name === name))
    if (!own) return fileAsDataUrl(agentId, topicId, name)
    const file = await appFileContent(appId, own.id)
    return `data:${file.media_type};base64,${file.content}`
}

export function AppPage({ app, topicId }: { app: AppDetail; topicId: string }) {
    const version = app.current_version
    const agentId = app.driver?.agent_id ?? ''
    const [paused, run] = usePaused(app.id, version)
    const state = useApps((s) => s.pageStates[app.id]?.state)
    const host = useMemo(() => appHost(app.id), [app.id])
    // A restart voids the frame's ticket, and with it the page's files: a reopened stream
    // mounts the frame again with a new one.
    const reopened = useNotifications((s) => Math.max(0, s.streamOpens - 1))

    if (paused) return <PausedPage onRun={run} />
    return (
        <SandboxedPage
            key={`${app.id}:${version}:${reopened}`}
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
            // An app file by its id or name, else an upload of the open conversation.
            resolveFile={(name) => appFileAsDataUrl(app.id, agentId, topicId, name)}
        />
    )
}
