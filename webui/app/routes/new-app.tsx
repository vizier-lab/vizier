import { AgentFaces, Button, EmptyState } from '@vizier/design'
import { useState } from 'react'
import { useNavigate } from 'react-router'
import { agentState } from '../api/endpoints/agents'
import { assetSrc } from '../lib/fileUrls'
import { newTopicId } from '../lib/newTopic'
import { Composer } from '../screens/chat/Composer'
import { PageFrame } from '../screens/shared/PageFrame'
import { useAgents } from '../stores/agents'
import { appFirstMessage } from '../stores/appFirstMessage'
import { useApps } from '../stores/apps'
import { useCapabilities } from '../stores/capabilities'
import { useDrafts } from '../stores/chatDrafts'
import { useNav } from '../stores/nav'
import { useSession } from '../stores/session'
import { toast } from '../stores/toasts'

/** A new app starts from what it should do: who builds it, then the words. Its name comes later. */
export default function NewApp() {
    const navigate = useNavigate()
    const appsOn = useCapabilities((s) => s.apps)
    const known = useCapabilities((s) => s.loaded)
    const agents = useAgents((s) => s.agents)
    const health = useAgents((s) => s.health)
    const lastAgent = useNav((s) => s.lastAgent)
    const userId = useSession((s) => s.user?.user_id)
    const [picked, setPicked] = useState<string>()
    const [creating, setCreating] = useState(false)

    const works = (id?: string) => agents.find((a) => a.agent_id === id && agentState(health[id!]) !== 'failed')
    const draft = `new-app.${userId ?? ''}`
    const builder = works(picked) ?? works(lastAgent) ?? agents.find((a) => works(a.agent_id)) ?? agents[0]

    if (known && !appsOn)
        return (
            <PageFrame title="New app" width="column">
                <EmptyState icon="app-window" title="Apps aren't available here" message="Apps run in the Vizier desktop app." className="my-auto border-transparent!" />
            </PageFrame>
        )
    if (!builder)
        return (
            <PageFrame title="New app" width="column">
                <EmptyState
                    icon="agent"
                    title="No agent to build it"
                    message="An agent builds and runs an app. Create one first."
                    action={<Button onClick={() => navigate('/agents/new')}>New agent</Button>}
                    className="my-auto border-transparent!"
                />
            </PageFrame>
        )

    return (
        <PageFrame title="New app" width="column">
            <div className="m-auto flex w-full max-w-680 flex-col gap-24 py-24">
                <h1 className="text-center text-balance type-display text-fg">What should this app do?</h1>
                <AgentFaces
                    label="Built by"
                    faces={agents.map((a) => ({
                        agentId: a.agent_id,
                        name: a.name,
                        imageSrc: assetSrc(a.avatar_url),
                        state: agentState(health[a.agent_id]) === 'failed' ? ('failed' as const) : undefined,
                    }))}
                    selected={builder.agent_id}
                    onSelect={setPicked}
                />
            </div>
            <div className="shrink-0 pb-24" inert={creating}>
                <Composer
                    agentId={builder.agent_id}
                    agentName={builder.name}
                    draft={draft}
                    busy={false}
                    placeholder={`Describe it, ${builder.name} builds it`}
                    onSend={(text, attachments, spoken) => {
                        if (creating) return
                        setCreating(true)
                        void useApps
                            .getState()
                            .create({ name: '', driver: builder.agent_id })
                            .then((app) => {
                                appFirstMessage.put({ appId: app.id, text, attachments, spoken })
                                navigate(`/apps/${app.id}/${newTopicId()}`)
                            })
                            .catch((e: unknown) => {
                                setCreating(false)
                                // The box emptied when it was sent.
                                useDrafts.getState().setText(draft, text)
                                toast.error("Couldn't start a new app", e instanceof Error ? e.message : undefined)
                            })
                    }}
                    onSendAudio={() => {}}
                    onCommand={() => {}}
                    onStop={() => {}}
                />
            </div>
        </PageFrame>
    )
}
