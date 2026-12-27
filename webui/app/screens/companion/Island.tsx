import { newTopicId } from '../../lib/newTopic'
import { Island, IslandAsk, IslandHead, IslandList, IslandOff, IslandTool, ListItem, Picker, Sigil, SigilProfilesProvider } from '@vizier/design'
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import type { Agent } from '../../api/endpoints/agents'
import { getInstanceZone } from '../../api/endpoints/timezone'
import { isDesktop, transport, type CompanionWanted, type DesktopCompanion } from '../../api/transport'
import { allows } from '../../lib/access'
import { bootstrapView, errorText } from '../../lib/desktop'
import { faceProfiles } from '../../lib/faces'
import { assetSrc } from '../../lib/fileUrls'
import { setInstanceZone } from '../../lib/timezone'
import { activeAccount, useAccounts } from '../../stores/accounts'
import { useAgentAccess } from '../../stores/agentAccess'
import { useAgents } from '../../stores/agents'
import { useCompanion } from '../../stores/companion'
import { useDesktop } from '../../stores/desktop'
import { useSession } from '../../stores/session'
import { Talk } from './Talk'

/** The agent last talked to here, offered first the next time. */
const LAST_AGENT = 'vizier.companion.agent'

function lastAgent(): string | null {
    try {
        return localStorage.getItem(LAST_AGENT)
    } catch {
        return null
    }
}

function rememberAgent(agentId: string) {
    try {
        localStorage.setItem(LAST_AGENT, agentId)
    } catch {
        /* storage blocked: the first agent is offered next time */
    }
}

/**
 * The island's whole page. Its window is exactly as large as what is drawn here, so nothing may
 * float outside the box, and every change of size is told to the shell.
 */
export function IslandPage() {
    const companion = transport.desktop?.companion
    if (!isDesktop || !companion) return null
    return <SignedIn companion={companion} />
}

/** Tells the shell how large the island is. */
export function useMeasured(companion: DesktopCompanion) {
    const [box, setBox] = useState<HTMLDivElement | null>(null)
    useEffect(() => {
        if (!box) return
        let last = ''
        const measure = () => {
            const { width, height } = box.getBoundingClientRect()
            const size = `${Math.ceil(width)}x${Math.ceil(height)}`
            if (size === last || height === 0) return
            last = size
            void companion.size(Math.ceil(width), Math.ceil(height)).catch(() => {})
        }
        const seen = new ResizeObserver(measure)
        seen.observe(box)
        measure()
        return () => seen.disconnect()
    }, [box, companion])
    return setBox
}

/** Something to say instead of a conversation, with the way to put the island away. */
function Said({ companion, title, children }: { companion: DesktopCompanion; title: string; children?: ReactNode }) {
    const box = useMeasured(companion)
    useEffect(() => {
        const key = (e: KeyboardEvent) => e.key === 'Escape' && void companion.end()
        window.addEventListener('keydown', key)
        return () => window.removeEventListener('keydown', key)
    }, [companion])
    return (
        <Island ref={box} windowed>
            <div className="flex items-start gap-8" data-tauri-drag-region>
                <div className="min-w-0 flex-1">
                    <IslandAsk title={title}>{children}</IslandAsk>
                </div>
                <IslandTool icon="close" label="Close (Esc)" onClick={() => void companion.end()} />
            </div>
        </Island>
    )
}

function SignedIn({ companion }: { companion: DesktopCompanion }) {
    const account = useAccounts((s) => activeAccount(s))
    const engine = useDesktop((s) => s.state)
    const { user, load } = useSession()
    const [zoneKnown, setZoneKnown] = useState(false)
    const agents = useAgents((s) => s.agents)
    const profiles = useMemo(() => faceProfiles(agents), [agents])

    // Another account has other agents and conversations: start over with it.
    const accountId = account?.id
    const first = useRef(accountId)
    useEffect(() => {
        if (first.current === undefined) first.current = accountId
        else if (accountId !== first.current) location.reload()
    }, [accountId])

    useEffect(() => {
        if (!user) void load()
        // Loads the person once their server answers again or they signed in again.
    }, [account?.status, engine?.state]) // eslint-disable-line react-hooks/exhaustive-deps

    const start = useAgents((s) => s.start)
    useEffect(() => {
        if (!user) return
        getInstanceZone()
            .then(setInstanceZone)
            .catch(() => {})
            .finally(() => setZoneKnown(true))
        return start()
    }, [user, start])

    const remote = account?.kind === 'server'
    if (remote && account.status === 'signed_out')
        return (
            <Said companion={companion} title={`You are signed out of ${account.label}`}>
                Open Vizier to sign in again.
            </Said>
        )
    if (!user || !zoneKnown) {
        if (remote && account.status !== 'ready' && account.status !== 'starting')
            return (
                <Said companion={companion} title={`${account.label} can’t be reached`}>
                    Open Vizier to see why.
                </Said>
            )
        if (!remote && engine && !['app', 'starting'].includes(bootstrapView(engine)))
            return (
                <Said companion={companion} title="Vizier isn’t ready">
                    Open Vizier to finish starting it.
                </Said>
            )
        return <Said companion={companion} title="Vizier is starting" />
    }
    return (
        <SigilProfilesProvider profiles={profiles}>
            <Opened companion={companion} serverName={remote ? account.label : undefined} />
        </SigilProfilesProvider>
    )
}

type Conversation = { agentId: string; topicId: string }

/** Which conversation the island is on, and why there may be none. */
function Opened({ companion, serverName }: { companion: DesktopCompanion; serverName?: string }) {
    const agents = useAgents((s) => s.agents)
    const status = useCompanion((s) => s.status)
    const access = useAgentAccess()
    const [conversation, setConversation] = useState<Conversation | null>(null)
    const [problem, setProblem] = useState<'which' | 'no_agent' | 'no_answer' | null>(null)
    const [asked, setAsked] = useState(0)
    /** What the island was asked to open while Companion was off, for when it is turned on. */
    const waiting = useRef<CompanionWanted | null>(null)
    const able = useMemo(() => agents.filter((a) => allows(a, 'chat')), [agents])

    const begin = useCallback(
        async (agentId: string, topicId: string) => {
            const name = useAgents.getState().agents.find((a) => a.agent_id === agentId)?.name ?? agentId
            if (!(await companion.begin(agentId, topicId, name))) return
            rememberAgent(agentId)
            setProblem(null)
            setConversation({ agentId, topicId })
        },
        [companion]
    )

    const open = useCallback(async () => {
        const wanted = (await companion.wanted()) ?? waiting.current
        waiting.current = null
        const now = await companion.status()
        if (now.open && !(wanted?.agent_id && wanted.topic_id)) {
            setProblem(null)
            return setConversation({ agentId: now.agent_id, topicId: now.topic_id })
        }
        if (!wanted) return
        if (!useAgentAccess.getState().companion) {
            waiting.current = wanted
            return
        }
        // Read again each time: agents may have come since the page loaded.
        await useAgents.getState().refresh()
        const ids = useAgents.getState().agents.filter((a) => allows(a, 'chat')).map((a) => a.agent_id)
        if (wanted.agent_id && wanted.topic_id && ids.includes(wanted.agent_id)) return begin(wanted.agent_id, wanted.topic_id)
        // With one agent there is nothing to ask.
        if (ids.length === 1) return begin(ids[0], newTopicId())
        setConversation(null)
        // Summoned again it is a new question: nothing typed, the last agent first.
        setAsked((n) => n + 1)
        setProblem(ids.length ? 'which' : 'no_agent')
    }, [companion, begin])

    const go = useCallback(() => {
        void open().catch((e) => {
            console.error('companion mode did not open', e)
            setConversation(null)
            setProblem('no_answer')
        })
    }, [open])

    const start = (agentId: string, topicId = newTopicId()) => void begin(agentId, topicId).catch(() => setProblem('no_answer'))

    // Turned on, here or on the settings page: goes on with what it was opened for.
    useEffect(() => {
        if (access.companion && waiting.current) go()
    }, [access.companion, go])

    useEffect(() => {
        let off: (() => void) | undefined
        let gone = false
        void companion.onOpen(go).then((fn) => (gone ? fn() : (off = fn)))
        go()
        return () => {
            gone = true
            off?.()
        }
    }, [companion, go])

    // Ended, from here or from the main window: the next opening starts anew.
    const isOpen = status?.open
    useEffect(() => {
        if (isOpen === false) setConversation(null)
    }, [isOpen])
    // Put away while it was off: turning Companion on later opens nothing.
    const visible = status?.visible
    useEffect(() => {
        if (visible === false) waiting.current = null
    }, [visible])

    if (access.ready && !access.companion) return <Off companion={companion} />
    if (problem === 'no_answer')
        return (
            <Said companion={companion} title={`${serverName ?? 'Vizier'} didn’t answer`}>
                Close this and open Companion again in a moment.
            </Said>
        )
    if (problem === 'no_agent')
        return (
            <Said companion={companion} title="No agent to chat with yet">
                Create an agent in Vizier, then open Companion again.
            </Said>
        )
    if (problem === 'which') return <Which key={asked} companion={companion} agents={able} onAgent={(agentId) => start(agentId)} />
    const agent = conversation && agents.find((a) => a.agent_id === conversation.agentId)
    if (!conversation || !status?.open) return <Blank companion={companion} />
    return (
        <Talk
            key={`${conversation.agentId}/${conversation.topicId}`}
            companion={companion}
            status={status}
            agent={{ agentId: conversation.agentId, name: agent?.name ?? conversation.agentId, imageSrc: assetSrc(agent?.avatar_url) }}
            topicId={conversation.topicId}
            agents={able}
            serverName={serverName}
            onAgent={(agentId) => start(agentId)}
            onTopic={(topicId) => start(conversation.agentId, topicId)}
        />
    )
}

/** Companion is switched off in this app. It can be turned on right here. */
function Off({ companion }: { companion: DesktopCompanion }) {
    const box = useMeasured(companion)
    const [busy, setBusy] = useState(false)
    const [error, setError] = useState<string>()
    useEffect(() => {
        const key = (e: KeyboardEvent) => e.key === 'Escape' && void companion.end()
        window.addEventListener('keydown', key)
        return () => window.removeEventListener('keydown', key)
    }, [companion])
    const turnOn = async () => {
        setBusy(true)
        setError(undefined)
        try {
            await useAgentAccess.getState().change({ companion: true })
        } catch (e) {
            setError(errorText(e, 'Companion could not be turned on.'))
        } finally {
            setBusy(false)
        }
    }
    return (
        <Island ref={box} windowed>
            <IslandOff
                busy={busy}
                error={error}
                onTurnOn={() => void turnOn()}
                onSettings={() => void transport.desktop?.agentAccess.openSettings()}
                onClose={() => void companion.end()}
            />
        </Island>
    )
}

/** Opened without a conversation: whose is it? */
function Which({ companion, agents, onAgent }: { companion: DesktopCompanion; agents: Agent[]; onAgent: (agentId: string) => void }) {
    const box = useMeasured(companion)
    const [query, setQuery] = useState('')
    const [last] = useState(lastAgent)
    const sorted = [...agents].sort((a, b) => Number(b.agent_id === last) - Number(a.agent_id === last))
    const found = sorted.filter((a) => a.name.toLowerCase().includes(query.trim().toLowerCase()))
    useEffect(() => {
        const key = (e: KeyboardEvent) => e.key === 'Escape' && void companion.end()
        window.addEventListener('keydown', key)
        return () => window.removeEventListener('keydown', key)
    }, [companion])
    return (
        <Island ref={box} windowed>
            <div className="flex items-center gap-8" data-tauri-drag-region>
                <h2 className="pointer-events-none min-w-0 flex-1 truncate type-body-strong">Open Companion with</h2>
                <IslandTool icon="close" label="Close (Esc)" onClick={() => void companion.end()} />
            </div>
            <IslandList>
                <Picker<Agent>
                    fill
                    label="Agents"
                    search={{ placeholder: 'Pick an agent', value: query, onChange: setQuery, autoFocus: true }}
                    sections={[{ items: found }]}
                    getKey={(a) => a.agent_id}
                    renderItem={(a) => (
                        <ListItem shape="bare" className="w-full" leading={<Sigil agentId={a.agent_id} size="xs" image={assetSrc(a.avatar_url)} />} title={a.name} />
                    )}
                    onSelect={(a) => onAgent(a.agent_id)}
                    empty="No agent matched. Try another word."
                />
            </IslandList>
        </Island>
    )
}

/** While it opens: the box in its usual place, so nothing jumps when the conversation is there. */
function Blank({ companion }: { companion: DesktopCompanion }) {
    const box = useMeasured(companion)
    return (
        <Island ref={box} windowed aria-busy>
            <IslandHead agent={{ agentId: 'vizier', name: 'Vizier' }} className="invisible" />
            <div className="h-96" />
        </Island>
    )
}
