// The app's page in its panel: the running version, with the app abilities.
// Its host is the one agent pages use; only the ticket, the database and the files are the app's.

import { Banner, Button } from '@vizier/design'
import { useEffect, useMemo } from 'react'
import { appFileContent, appFiles, saveAppState, type AppDetail } from '../../api/endpoints/apps'
import { CHANNEL } from '../../api/endpoints/chat'
import { showApp, stopTest, useTestRuns, type TestRun } from '../../lib/apps/testRun'
import { useNotifications } from '../../stores/notifications'
import { toast } from '../../stores/toasts'
import { PausedPage, usePaused } from '../chat/client/PausedPage'
import { SandboxedPage } from '../chat/client/SandboxedPage'
import { appHost, testHost } from '../chat/client/appHost'
import { fileAsDataUrl } from '../chat/UiPages'

async function appFileAsDataUrl(appId: string, agentId: string, topicId: string, name: string): Promise<string> {
    const own = ((await appFiles(appId)) ?? []).find((f) => f.id === name || f.name === name)
    if (!own) return fileAsDataUrl(agentId, topicId, name)
    const file = await appFileContent(appId, own.id)
    return `data:${file.media_type};base64,${file.content}`
}

export function AppPage({ app, topicId }: { app: AppDetail; topicId: string }) {
    const version = app.current_version
    const agentId = app.driver?.agent_id ?? ''
    const [paused, run] = usePaused(app.id, version)
    const host = useMemo(() => appHost({ id: app.id, name: app.name, current_version: version }, agentId), [app.id, app.name, version, agentId])
    // A restart voids the frame's ticket, and with it the page's files: a reopened stream
    // mounts the frame again with a new one.
    const reopened = useNotifications((s) => Math.max(0, s.streamOpens - 1))

    const test = useTestRuns((s) => s.runs[app.id])
    useEffect(() => showApp(app.id), [app.id])

    if (test) return <TestedPage app={app} topicId={topicId} run={test} />
    if (paused) return <PausedPage onRun={run} />
    return (
        <SandboxedPage
            key={`${app.id}:${version}:${reopened}`}
            fill
            app={host}
            agentId={agentId}
            topicId={topicId}
            channel={CHANNEL}
            pageId={app.id}
            version={version}
            title={app.name}
            onSaveState={(value) =>
                void saveAppState(app.id, value).catch((e: unknown) =>
                    toast.error("Couldn't save the app's state", e instanceof Error ? e.message : undefined)
                )
            }
            onSend={app.driver ? (text, data) => void host.send(topicId, text, [], Date.now()).catch(() => void data) : undefined}
            // An app file by its id or name, else an upload of the open conversation.
            resolveFile={(name) => appFileAsDataUrl(app.id, agentId, topicId, name)}
        />
    )
}

/** The page as the driver is trying it, over a copy of the data, with the person's Stop. */
function TestedPage({ app, topicId, run }: { app: AppDetail; topicId: string; run: TestRun }) {
    const agentId = app.driver?.agent_id ?? ''
    const host = useMemo(() => testHost(app, agentId, run), [run]) // eslint-disable-line react-hooks/exhaustive-deps
    return (
        <div className="flex min-h-0 flex-1 flex-col">
            <div className="px-12 pt-12 pr-92">
                <Banner
                    tone="working"
                    title={`${app.driver?.name ?? 'The agent'} is testing ${run.test.staged ? 'a change' : `v${run.test.version}`}`}
                    actions={
                        <Button size="sm" onClick={() => stopTest(app.id)}>
                            Stop
                        </Button>
                    }
                >
                    <p className="type-small text-muted">On a copy of your data. Nothing here is saved.</p>
                </Banner>
            </div>
            <SandboxedPage
                key={run.test.path}
                fill
                app={host}
                agentId={agentId}
                topicId={topicId}
                channel={CHANNEL}
                pageId={app.id}
                version={run.test.version}
                title={app.name}
                onSend={(text) => run.sent(text)}
                resolveFile={(name) => appFileAsDataUrl(app.id, agentId, topicId, name)}
            />
        </div>
    )
}
