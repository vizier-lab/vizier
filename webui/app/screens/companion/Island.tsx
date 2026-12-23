import { Island, IslandAsk, IslandHead, IslandList, IslandTool, ListItem, Picker, Sigil, SigilProfilesProvider } from '@vizier/design'
import { nanoid } from 'nanoid'
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import type { Agent } from '../../api/endpoints/agents'
import { integrationKinds } from '../../api/endpoints/integrations'
import { getInstanceZone } from '../../api/endpoints/timezone'
import { isDesktop, transport, type DesktopCompanion } from '../../api/transport'
import { loadAddons, useAddons } from '../../lib/clientTools/addons'
import { COMPUTER_ADDON } from '../../lib/clientTools/computer'
import { bootstrapView } from '../../lib/desktop'
import { faceProfiles } from '../../lib/faces'
import { assetSrc } from '../../lib/fileUrls'
import { setInstanceZone } from '../../lib/timezone'
import { activeAccount, useAccounts } from '../../stores/accounts'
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
    const addons = useAddons((s) => s.byAgent)
    const status = useCompanion((s) => s.status)
    const [conversation, setConversation] = useState<Conversation | null>(null)
    const [problem, setProblem] = useState<'which' | 'old_server' | 'no_agent' | null>(null)
    const [asked, setAsked] = useState(0)
    const able = useMemo(() => agents.filter((a) => addons[a.agent_id]?.has(COMPUTER_ADDON)), [agents, addons])

    const begin = useCallback(
        async (agentId: string, topicId: string) => {
            const name = useAgents.getState().agents.find((a) => a.agent_id === agentId)?.name ?? agentId
            if (!(await companion.begin(agentId, topicId, name))) return false
            rememberAgent(agentId)
            setProblem(null)
            setConversation({ agentId, topicId })
            return true
        },
        [companion]
    )

    const open = useCallback(async () => {
        const wanted = await companion.wanted()
        const now = await companion.status()
        if (now.open && !(wanted?.agent_id && wanted.topic_id)) {
            setProblem(null)
            return setConversation({ agentId: now.agent_id, topicId: now.topic_id })
        }
        if (!wanted) return
        // Read again each time: a connection may have been added since the page loaded.
        await useAgents.getState().refresh()
        const ids = useAgents.getState().agents.map((a) => a.agent_id)
        if (wanted.agent_id && wanted.topic_id && (await begin(wanted.agent_id, wanted.topic_id))) return
        await loadAddons(ids)
        const on = ids.filter((id) => useAddons.getState().byAgent[id]?.has(COMPUTER_ADDON))
        // With one agent there is nothing to ask.
        if (on.length === 1 && on[0] !== wanted.agent_id && (await begin(on[0], nanoid(10)))) return
        setConversation(null)
        if (on.length > 1) {
            // Summoned again it is a new question: nothing typed, the last agent first.
            setAsked((n) => n + 1)
            return setProblem('which')
        }
        const kinds = await integrationKinds('addon').catch(() => null)
        setProblem(kinds && !kinds.some((k) => k.id === COMPUTER_ADDON) ? 'old_server' : 'no_agent')
    }, [companion, begin])

    useEffect(() => {
        const go = () => void open().catch((e) => console.error('companion mode did not open', e))
        let off: (() => void) | undefined
        let gone = false
        void companion.onOpen(go).then((fn) => (gone ? fn() : (off = fn)))
        go()
        return () => {
            gone = true
            off?.()
        }
    }, [companion, open])

    // Ended, from here or from the main window: the next opening starts anew.
    const isOpen = status?.open
    useEffect(() => {
        if (isOpen === false) setConversation(null)
    }, [isOpen])

    if (problem === 'old_server')
        return (
            <Said companion={companion} title={`${serverName ?? 'Vizier'} needs an update`}>
                Companion mode needs a newer Vizier on the server. Ask whoever runs it to update, or switch to This computer.
            </Said>
        )
    if (problem === 'no_agent')
        return (
            <Said companion={companion} title="No agent can see your computer yet">
                In Vizier, open an agent, go to Connections, then Addons, and add Companion.
            </Said>
        )
    if (problem === 'which') return <Which key={asked} companion={companion} agents={able} onAgent={(agentId) => void begin(agentId, nanoid(10))} />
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
            onAgent={(agentId) => void begin(agentId, nanoid(10))}
            onTopic={(topicId = nanoid(10)) => void begin(conversation.agentId, topicId)}
        />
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
