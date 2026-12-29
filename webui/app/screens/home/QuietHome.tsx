import { AgentFaces, AppRow, FaceTile, HomeRow, Icon, Picker, SectionHeading, Skeleton } from '@vizier/design'
import { nanoid } from 'nanoid'
import { useState, type ReactNode } from 'react'
import { Link, useLocation, useNavigate } from 'react-router'
import { agentState, type Agent } from '../../api/endpoints/agents'
import { assetSrc } from '../../lib/fileUrls'
import { relativeTime } from '../../lib/format'
import { actionFor, faceOrder, headline } from '../../lib/home'
import { useAgents } from '../../stores/agents'
import { useApps } from '../../stores/apps'
import { useCapabilities } from '../../stores/capabilities'
import { handoff } from '../../stores/handoff'
import { useNav } from '../../stores/nav'
import { useSession } from '../../stores/session'
import { withNewAgent } from '../agents/NewAgent'
import { Composer } from '../chat/Composer'
import { appDetail, useRailList } from '../shell/useRailList'
import { useHome } from './useHome'

/** How many faces and waiting rows fit before the rest go behind "All" and "more". */
const ROOM = { desktop: { faces: 6, waiting: 3 }, phone: { faces: 4, waiting: 2 } }

const LINK = 'underline underline-offset-2 hover:text-fg'

/** Every agent the person can use, searchable, behind the last tile. */
function AllTile({ hidden, onPick, phone }: { hidden: number; onPick: (id: string) => void; phone: boolean }) {
    const agents = useAgents((s) => s.agents)
    const health = useAgents((s) => s.health)
    const [open, setOpen] = useState(false)
    const [query, setQuery] = useState('')
    const q = query.trim().toLowerCase()
    const matching = agents.filter((a) => !q || a.name.toLowerCase().includes(q) || a.agent_id.includes(q))
    return (
        <Picker
            label="Agents"
            align="end"
            sheet={phone ? 'Agents' : undefined}
            open={open}
            onOpenChange={setOpen}
            trigger={<FaceTile label={`All ${agents.length}`} mark={`+${hidden}`} />}
            search={{ placeholder: 'Search agents', value: query, onChange: setQuery, total: `${agents.length}` }}
            sections={[{ items: matching }]}
            empty="No agent by that name"
            getKey={(a) => a.agent_id}
            renderItem={(a) => (
                <span className="flex min-w-0 items-center gap-8">
                    <span className="truncate type-body text-fg">{a.name}</span>
                    {agentState(health[a.agent_id]) === 'failed' && <span className="type-small text-failed-text">Failed</span>}
                </span>
            )}
            onSelect={(a) => {
                onPick(a.agent_id)
                setOpen(false)
            }}
        />
    )
}

/** The person's apps, which a phone has no rail to show. */
function Apps({ agents }: { agents: Agent[] }) {
    const nameApp = useApps((s) => s.name)
    const { apps } = useRailList(agents)
    const rows = apps.flatMap((e) => (e.type === 'row' ? [e.row] : e.rows))
    return (
        <section aria-label="Apps" className="flex flex-col gap-2 pt-12">
            <SectionHeading label="Apps" onAdd={() => nameApp({ title: '' })} addLabel="New app" />
            {rows.map((e) => (
                <AppRow
                    key={e.id}
                    name={e.app.name}
                    icon={e.app.icon}
                    detail={appDetail(e.app)}
                    noDriver={!e.app.driver}
                    count={e.count}
                    className="rounded-lg"
                    href={`/apps/${e.id}`}
                />
            ))}
        </section>
    )
}

/**
 * Home for someone with agents: what waits for them, a message box, and who it goes to. Nothing
 * else, so that the one thing to do is the thing in sight.
 */
export function QuietHome({ phone }: { phone: boolean }) {
    const navigate = useNavigate()
    const { pathname, search } = useLocation()
    const agents = useAgents((s) => s.agents)
    const health = useAgents((s) => s.health)
    const user = useSession((s) => s.user)
    const canCreate = useSession((s) => s.can('agents:create'))
    const appsOn = useCapabilities((s) => s.apps)
    const lastAgent = useNav((s) => s.lastAgent)
    const { waiting, recent, failed } = useHome()
    const [picked, setPicked] = useState<string>()
    const [more, setMore] = useState(false)
    const room = phone ? ROOM.phone : ROOM.desktop

    const works = (id?: string) => agents.find((a) => a.agent_id === id && agentState(health[id!]) !== 'failed')
    const target = works(picked) ?? works(lastAgent) ?? agents.find((a) => works(a.agent_id)) ?? agents[0]
    const solo = agents.length === 1
    const ids = agents.map((a) => a.agent_id)
    // One over the room is shown as it is: an "All" tile would take the same place.
    const fits = agents.length <= room.faces + 1
    const shown = faceOrder(ids, recent ?? [], fits ? agents.length : room.faces, target?.agent_id)
    const byId = new Map(agents.map((a) => [a.agent_id, a]))
    const faces = shown.map((id) => {
        const a = byId.get(id)!
        const state = agentState(health[id])
        return {
            agentId: id,
            name: a.name,
            imageSrc: assetSrc(a.avatar_url),
            state: state === 'failed' ? ('failed' as const) : recent?.some((r) => r.agent_id === id && r.working) ? ('working' as const) : undefined,
        }
    })
    // A failed agent can't take a message, so pressing it opens its conversation, which says why.
    const pick = (id: string) => (agentState(health[id]) === 'failed' ? navigate(`/${id}/chat`) : setPicked(id))

    const loading = !waiting && !failed.waiting
    const rows = waiting ? (more ? waiting : waiting.slice(0, room.waiting)) : []
    const rest = (waiting?.length ?? 0) - rows.length
    const last = recent?.[0]

    let resume: ReactNode = null
    if (last)
        resume = (
            <span className="min-w-0 truncate">
                {last.working ? `${byId.get(last.agent_id)?.name ?? last.agent_id} is working on ` : 'Pick up '}
                <Link to={last.href} className={LINK}>
                    {last.title}
                </Link>
                {!last.working && ` with ${byId.get(last.agent_id)?.name ?? last.agent_id}, ${relativeTime(last.last_activity)}`}
            </span>
        )

    return (
        // Auto margins centre the column, and still let it scroll once it is taller than the page.
        <div className="m-auto flex w-full max-w-680 shrink-0 flex-col gap-24 px-32 pt-24 pb-48 max-sm:px-16 max-sm:pb-24">
            {loading ? (
                <Skeleton className="h-32 w-320 max-w-full self-center" />
            ) : (
                <h1 className="text-center text-balance type-display text-fg">{headline(waiting?.length ?? 0, user?.username)}</h1>
            )}
            {rows.length > 0 && (
                <div className="flex flex-col">
                    <ul aria-label="Waiting for you" className="flex flex-col">
                        {rows.map((w) => {
                            const name = byId.get(w.agent_id)?.name ?? w.agent_id
                            return (
                                <HomeRow
                                    key={`${w.kind}:${w.agent_id}:${w.href}:${w.title}`}
                                    agentId={w.agent_id}
                                    imageSrc={assetSrc(byId.get(w.agent_id)?.avatar_url)}
                                    title={w.title}
                                    detail={w.detail ? `${name} · ${w.detail}` : name}
                                    action={actionFor[w.kind]}
                                    href={w.href}
                                    onClick={(e) => {
                                        if (e.metaKey || e.ctrlKey || e.shiftKey) return
                                        e.preventDefault()
                                        navigate(w.href)
                                    }}
                                />
                            )
                        })}
                    </ul>
                    {rest > 0 && (
                        <button type="button" onClick={() => setMore(true)} className="self-center py-8 type-small text-faint hover:text-fg">
                            {`${rest} more`}
                        </button>
                    )}
                </div>
            )}
            {target && (
                <Composer
                    agentId={target.agent_id}
                    agentName={target.name}
                    // Still there after a file dropped here has been imported.
                    draft={`home.${user?.user_id ?? ''}`}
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
                />
            )}
            {!solo && (
                <AgentFaces label="Send to" faces={faces} selected={target?.agent_id} onSelect={pick}>
                    {!fits && <AllTile hidden={agents.length - shown.length} onPick={pick} phone={phone} />}
                    {phone && canCreate && <FaceTile label="New" aria-label="New agent" onClick={() => navigate(withNewAgent(`${pathname}${search}`))} />}
                </AgentFaces>
            )}
            <div className="flex flex-wrap items-center justify-center gap-x-16 gap-y-4 type-small text-faint">
                {failed.waiting && <span>What is waiting could not be loaded. Trying again.</span>}
                {resume}
                {failed.recent && !recent && <span>Recent conversations could not be loaded. Trying again.</span>}
                {target && (
                    <Link to={`/${target.agent_id}/chat`} className={`inline-flex items-center gap-4 ${LINK}`}>
                        {`Open ${target.name}'s chat`}
                        <Icon name="chevron-right" size={13} />
                    </Link>
                )}
                {phone && canCreate && solo && (
                    <button type="button" onClick={() => navigate(withNewAgent(`${pathname}${search}`))} className={LINK}>
                        New agent
                    </button>
                )}
            </div>
            {phone && appsOn && <Apps agents={agents} />}
        </div>
    )
}
