import { AgentSwitcher, Button, HomeRow, HomeSection, Icon, PageBar, PageHeader, Picker, Skeleton } from '@vizier/design'
import { nanoid } from 'nanoid'
import { useEffect, useMemo, useState } from 'react'
import { useNavigate } from 'react-router'
import { agentState } from '../api/endpoints/agents'
import { getOverview, type Overview } from '../api/endpoints/overview'
import { assetSrc } from '../lib/fileUrls'
import { relativeTime } from '../lib/format'
import { greetingMeta } from '../lib/overview'
import { zoned } from '../lib/timezone'
import { useMobile } from '../lib/useMobile'
import { Composer } from '../screens/chat/Composer'
import { ActivityPanel } from '../screens/home/ActivityPanel'
import { AllAgents } from '../screens/home/AllAgents'
import { FirstRun } from '../screens/home/FirstRun'
import { MobileHome } from '../screens/home/MobileHome'
import { useHome } from '../screens/home/useHome'
import { WaitingList } from '../screens/home/WaitingSection'
import { ConnectionBanner } from '../screens/shared/ConnectionBanner'
import { NotificationsBell } from '../screens/shared/NotificationsBell'
import { ScrollUnder, UNDER_BAR } from '../screens/shared/TopOverlay'
import { useAgents } from '../stores/agents'
import { handoff } from '../stores/handoff'
import { useNav } from '../stores/nav'
import { useNotifications } from '../stores/notifications'
import { useSession } from '../stores/session'

const greeting = (username?: string) => {
    const hour = zoned(new Date()).getHours()
    const part = hour < 12 ? 'morning' : hour < 18 ? 'afternoon' : 'evening'
    return username ? `Good ${part}, ${username}.` : `Good ${part}.`
}

/** Who a message typed on Home goes to: the agent last talked to, or another from the list. */
function AgentChoice({ value, onChange }: { value: string; onChange: (id: string) => void }) {
    const agents = useAgents((s) => s.agents)
    const health = useAgents((s) => s.health)
    const [open, setOpen] = useState(false)
    const [query, setQuery] = useState('')
    const current = agents.find((a) => a.agent_id === value)
    const q = query.trim().toLowerCase()
    const matching = agents.filter((a) => !q || a.name.toLowerCase().includes(q) || a.agent_id.includes(q))
    if (!current) return null
    return (
        <Picker
            label="Agents"
            align="end"
            open={open}
            onOpenChange={setOpen}
            trigger={<AgentSwitcher compact agentId={current.agent_id} name={current.name} state={agentState(health[current.agent_id])} />}
            search={{ placeholder: 'Search agents', value: query, onChange: setQuery, total: `${agents.length}` }}
            sections={[{ items: matching }]}
            empty="No agent by that name"
            getKey={(a) => a.agent_id}
            renderItem={(a) => {
                const failed = agentState(health[a.agent_id]) === 'failed'
                return (
                    <span className="flex min-w-0 items-center gap-8">
                        <span className={failed ? 'truncate type-body text-faint' : 'truncate type-body text-fg'}>{a.name}</span>
                        {failed && <span className="type-small text-failed-text">Failed</span>}
                        {a.agent_id === value && <Icon name="check" size={15} />}
                    </span>
                )
            }}
            onSelect={(a) => {
                // A failed agent can't take a message, so choosing it does nothing.
                if (agentState(health[a.agent_id]) === 'failed') return
                onChange(a.agent_id)
                setOpen(false)
            }}
        />
    )
}

/** Home for someone with agents: say something to anyone, see what waits, pick up a conversation. */
function StartingPage({ hello }: { hello: string }) {
    const navigate = useNavigate()
    const agents = useAgents((s) => s.agents)
    const lastAgent = useNav((s) => s.lastAgent)
    const chats = useNotifications((s) => s.chats)
    const canCreate = useSession((s) => s.can('agents:create'))
    const { waiting, recent, failed } = useHome()
    const [to, setTo] = useState<string>()
    const [showAll, setShowAll] = useState(false)
    const [overview, setOverview] = useState<Overview>()

    useEffect(() => {
        let alive = true
        const load = () => getOverview().then((o) => alive && setOverview(o), () => {})
        void load()
        const id = setInterval(() => document.visibilityState === 'visible' && void load(), 30_000)
        return () => {
            alive = false
            clearInterval(id)
        }
    }, [agents.length])

    const target = useMemo(() => {
        const pick = to ?? lastAgent
        return agents.find((a) => a.agent_id === pick) ?? agents[0]
    }, [agents, to, lastAgent])
    const unread = (href: string) => chats.some((c) => c.href === href && c.unread > 0)
    const solo = agents.length === 1

    const header = (
        <PageBar
            actions={
                <>
                    {canCreate && (
                        <Button variant="primary" icon="plus" onClick={() => navigate('/?new=1')}>
                            New agent
                        </Button>
                    )}
                    <NotificationsBell />
                </>
            }
        >
            <PageHeader size="bar" title={hello} meta={overview ? greetingMeta(overview) : undefined} />
        </PageBar>
    )

    if (showAll)
        return (
            <ScrollUnder bar={header}>
                <AllAgents onBack={() => setShowAll(false)} />
            </ScrollUnder>
        )

    return (
        <ScrollUnder bar={header}>
            <div className={`flex min-h-0 flex-1 flex-col overflow-y-auto ${UNDER_BAR}`}>
                <div className="mx-auto flex w-full max-w-760 flex-col gap-32 px-32 pt-24 pb-32 max-sm:px-20">
                    <ActivityPanel onShowAll={() => setShowAll(true)} />
                    <WaitingList waiting={waiting} />
                    <HomeSection
                        title="Recent"
                        busy={!recent && !failed.recent}
                        footer={
                            !solo && (
                                <button type="button" onClick={() => setShowAll(true)} className="mt-10 inline-flex items-center gap-4 self-start type-small text-faint hover:text-fg hover:underline">
                                    {`All ${agents.length} agents`}
                                    <Icon name="chevron-right" size={13} />
                                </button>
                            )
                        }
                    >
                        {!recent && !failed.recent &&
                            [46, 62, 38].map((w) => (
                                <li key={w} className="flex min-h-36 items-center gap-12 px-10">
                                    <Skeleton className="size-22" />
                                    <Skeleton className="h-12" style={{ width: `${w}%` }} />
                                </li>
                            ))}
                        {failed.recent && <li className="list-none px-10 type-small text-faint">Recent conversations could not be loaded. They will be tried again in a moment.</li>}
                        {recent?.length === 0 && <li className="list-none px-10 type-small text-faint">Your conversations will be listed here, whichever agent they were with.</li>}
                        {recent?.map((r) => {
                            const agent = agents.find((a) => a.agent_id === r.agent_id)
                            return (
                                <HomeRow
                                    key={`${r.agent_id}:${r.channel}:${r.latest_topic}`}
                                    agentId={r.agent_id}
                                    agentName={agent?.name ?? r.agent_id}
                                    imageSrc={assetSrc(agent?.avatar_url)}
                                    title={r.title}
                                    meta={relativeTime(r.last_activity)}
                                    working={r.working}
                                    unread={unread(r.href)}
                                    href={r.href}
                                    onClick={(e) => {
                                        e.preventDefault()
                                        navigate(r.href)
                                    }}
                                />
                            )
                        })}
                    </HomeSection>
                </div>
            </div>
            {target && (
                <div className="relative mx-auto w-full max-w-760 shrink-0 px-24 pb-12">
                    {/* The list fades out behind the box, as the chat's messages do, instead of a hard edge. */}
                    <div aria-hidden className="pointer-events-none absolute inset-x-0 -top-48 h-48 bg-gradient-to-t from-panel via-panel/80 to-transparent" />
                    <Composer
                        agentId={target.agent_id}
                        agentName={target.name}
                        sttEnabled={false}
                        ttsEnabled={false}
                        busy={false}
                        placeholder={`Message ${target.name}`}
                        onSend={(text, attachments, spoken) => {
                            // A new conversation, which sends the message once it has connected.
                            const topicId = nanoid(10)
                            handoff.put({ agentId: target.agent_id, topicId, text, attachments, spoken })
                            navigate(`/${target.agent_id}/chat/${topicId}`)
                        }}
                        onSendAudio={() => {}}
                        onCommand={() => {}}
                        onStop={() => {}}
                        footTrailing={!solo && <AgentChoice value={target.agent_id} onChange={setTo} />}
                    />
                </div>
            )}
        </ScrollUnder>
    )
}

export default function Home() {
    const agents = useAgents((s) => s.agents)
    const loaded = useAgents((s) => s.loaded)
    const health = useAgents((s) => s.health)
    const user = useSession((s) => s.user)
    const mobile = useMobile()
    const hello = greeting(user?.username)
    const firstRun = loaded && agents.length === 0

    if (mobile && !firstRun) return <MobileHome agents={agents} health={health} />

    return (
        <div className="relative flex min-h-0 flex-1 flex-col">
            {firstRun && !mobile && (
                <div className="absolute top-16 right-20 z-10">
                    <NotificationsBell />
                </div>
            )}
            {/* Below the bell, which is all the header a first run has. */}
            {firstRun && !mobile && <ConnectionBanner className="mt-48 pt-12" />}
            {firstRun ? (
                <div className="flex min-h-0 flex-1 flex-col overflow-y-auto">
                    <div className="mx-auto w-full max-w-760 px-32 pt-48 pb-32 max-sm:px-20 max-sm:pt-24">
                        <FirstRun hello={user ? `Welcome, ${user.username}.` : 'Welcome.'} />
                    </div>
                </div>
            ) : loaded ? (
                <StartingPage hello={hello} />
            ) : null}
        </div>
    )
}
