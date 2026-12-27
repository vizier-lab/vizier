import { Button, EntryRow, JournalEntryRow, LoadMore, Skeleton, TextLink } from '@vizier/design'
import { Fragment, useCallback, useEffect, useState, type ReactNode } from 'react'
import { useParams, useSearchParams } from 'react-router'
import { getAgent, type AgentDetail } from '../api/endpoints/agents'
import { dreamStatus, triggerDream, type DreamStatus } from '../api/endpoints/dream'
import { learningPage, type LearningChange, type LearningItem } from '../api/endpoints/learning'
import { useAgentAllows } from '../lib/access'
import { cost, duration } from '../lib/format'
import {
    byDay,
    CHANGE_KIND,
    CHANGE_WORD,
    changeHref,
    changeName,
    clock,
    dreamHeadline,
    itemId,
    leadLine,
    merge,
    pastMoment,
    type LearningDay,
} from '../lib/learning'
import { isCut, PageEmpty, Section, Sections, useGo } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { toast } from '../stores/toasts'

const POLL_MS = 3000

/** What the agent learned from its chats, day by day, and what its dreams tidied. */
export default function AgentLearning() {
    const { agentId = '' } = useParams()
    return <Learning key={agentId} agentId={agentId} />
}

function Learning({ agentId }: { agentId: string }) {
    const go = useGo()
    const edits = useAgentAllows(agentId, 'edit_config')
    const [params] = useSearchParams()
    const [items, setItems] = useState<LearningItem[] | null>(null)
    const [error, setError] = useState<string>()
    const [next, setNext] = useState<string | null>(null)
    const [status, setStatus] = useState<DreamStatus | null>(null)
    const [agent, setAgent] = useState<AgentDetail | null>(null)
    const [loading, setLoading] = useState(false)
    const [open, setOpen] = useState<ReadonlySet<string>>(new Set())
    /** Days shown past their first rows. */
    const [full, setFull] = useState<ReadonlySet<string>>(new Set())
    /** The one a link led to, and whether it has been brought into view. */
    const [target, setTarget] = useState(() => ({ id: params.get('entry') ?? params.get('cycle'), reached: false }))

    const refresh = useCallback(async () => {
        const [p, s] = await Promise.allSettled([learningPage(agentId), dreamStatus(agentId)])
        if (p.status === 'fulfilled') {
            const { items: newest, next } = p.value
            // Older days already loaded stay: following a running dream must not fold the list.
            setItems((have) => merge(have ?? [], newest))
            setNext((was) => was ?? next)
            setError(undefined)
        } else setError(p.reason instanceof Error ? p.reason.message : 'Try again in a moment.')
        if (s.status === 'fulfilled') setStatus(s.value)
    }, [agentId])
    useEffect(() => void refresh(), [refresh])
    useEffect(() => void getAgent(agentId).then(setAgent, () => {}), [agentId])

    // While a dream runs, follow it.
    const running = status !== null && status.status !== 'idle'
    useEffect(() => {
        if (!running) return
        const t = setInterval(() => void refresh(), POLL_MS)
        return () => clearInterval(t)
    }, [running, refresh])

    const dreamNow = async () => {
        try {
            await triggerDream(agentId)
            void refresh()
        } catch (e) {
            const message = e instanceof Error ? e.message : undefined
            if (message?.includes('nothing new to review')) toast.info(message)
            else toast.error("Couldn't start a dream", message)
        }
    }

    const older = useCallback(async () => {
        if (!next) return
        setLoading(true)
        try {
            const page = await learningPage(agentId, next)
            setItems((have) => merge(have ?? [], page.items))
            // An empty string, not null: a refresh must not start the list over once it is all here.
            setNext(page.next ?? '')
        } catch (e) {
            toast.error("Couldn't load older days", e instanceof Error ? e.message : undefined)
        } finally {
            setLoading(false)
        }
    }, [agentId, next])

    const show = (id: string) => setTarget({ id, reached: false })

    // Opens the linked item and brings it into view, reading further back until it is there.
    useEffect(() => {
        const { id, reached } = target
        if (!id || reached || !items) return
        if (!items.some((item) => itemId(item) === id)) {
            if (next && !loading) void older()
            return
        }
        setOpen((have) => new Set(have).add(id))
        setTarget({ id, reached: true })
        // After the row has been drawn open.
        requestAnimationFrame(() => document.getElementById(id)?.scrollIntoView({ block: 'center', behavior: 'smooth' }))
    }, [target, items, next, loading, older])

    const toggle = (id: string, to: boolean) =>
        setOpen((have) => {
            const now = new Set(have)
            if (to) now.add(id)
            else now.delete(id)
            return now
        })

    const changes = (list: LearningChange[]) =>
        list.length === 0
            ? undefined
            : list.map((c) => {
                  const href = changeHref(agentId, c)
                  const name = changeName(c)
                  return (
                      <EntryRow
                          key={`${c.kind}/${c.bundle}/${c.name}`}
                          name={c.exists ? name : <span title="It no longer exists">{name}</span>}
                          mono={c.kind !== 'task'}
                          detail={CHANGE_KIND[c.kind]}
                          fact={CHANGE_WORD[c.action]}
                          off={!c.exists}
                          {...(href ? go(href) : {})}
                      />
                  )
              })

    const row = (item: LearningItem) => {
        const id = itemId(item)
        const shared = { id, key: id, open: open.has(id), onOpenChange: (to: boolean) => toggle(id, to), highlighted: target.id === id }
        if (item.type === 'dream') {
            const live = item.state === 'running'
            const facts = [
                item.duration_ms != null && `Took ${duration(item.duration_ms)}`,
                item.cost_usd != null && cost(item.cost_usd),
                item.more > 0 && `And ${item.more} more changes, not listed`,
            ]
            return (
                <JournalEntryRow
                    {...shared}
                    time={clock(item.started_at)}
                    headline={dreamHeadline(item, status?.total_entries)}
                    tone={item.state === 'failed' ? 'failed' : undefined}
                    dream
                    live={live}
                    source={live ? 'Dreaming now' : 'Dream'}
                    report={item.report || undefined}
                    changes={changes(item.changes)}
                    foot={line(facts)}
                />
            )
        }
        const [first, ...lessons] = item.learned
        const review = item.reviewed
        const facts = [
            item.chat && <TextLink {...go(item.chat.href)}>Open the chat</TextLink>,
            review ? (
                <>
                    Reviewed by the dream{' '}
                    <TextLink onClick={() => show(review.cycle_id)}>{review.at ? pastMoment(review.at) : 'that followed'}</TextLink>
                </>
            ) : (
                'Waiting for the next dream'
            ),
            item.cost_usd != null && cost(item.cost_usd),
        ]
        return (
            <JournalEntryRow
                {...shared}
                time={clock(item.at)}
                headline={first ?? `Noticed: ${item.noticed[0]}`}
                tone={first ? undefined : 'soft'}
                source={item.chat?.title ?? 'Chat not available'}
                lessons={lessons}
                noticed={first ? item.noticed : item.noticed.slice(1)}
                changes={changes(item.changes)}
                foot={line(facts)}
            />
        )
    }

    const day = (d: LearningDay) => {
        const cut = isCut(d.items.length) && !full.has(d.key) && !d.items.some((item) => itemId(item) === target.id)
        return (
            <Section key={d.key} id={d.key} title={d.title} description={d.summary || undefined} sticky={d.items.length > 4}>
                <ul className="@container -mx-8 -my-10 flex flex-col">{(cut ? d.items.slice(0, 10) : d.items).map(row)}</ul>
                {cut && (
                    <Button size="sm" className="self-start" onClick={() => setFull((have) => new Set(have).add(d.key))}>
                        Show all {d.items.length}
                    </Button>
                )}
            </Section>
        )
    }

    const now = (primary?: boolean) => (
        <Button variant={primary ? 'primary' : 'secondary'} icon="dreams" loading={running} onClick={() => void dreamNow()}>
            {running ? 'Dreaming…' : 'Dream now'}
        </Button>
    )

    const name = agent?.name ?? 'It'
    const off = agent !== null && !agent.reflection_enabled
    const lead: ReactNode = off ? (
        <>
            {name} doesn’t learn from its chats.{' '}
            {edits && <TextLink {...go(`/${agentId}/config`)}>Turn it on in Config</TextLink>}
        </>
    ) : (
        status && leadLine({ unreviewed: status.unreviewed, nextDream: status.next_dream })
    )

    return (
        <PageFrame title="Learning" width="column" actions={!!items?.length && now()}>
            {error && !items ? (
                <PageEmpty kind="error" title="Couldn’t load what it learned" message={error} />
            ) : !items ? (
                <Skeleton variant="sections" />
            ) : items.length === 0 ? (
                <PageEmpty
                    kind="empty"
                    icon="notebook-pen"
                    title="Nothing learned yet"
                    message={off ? `${name} doesn’t learn from its chats.` : `A few minutes after a chat goes quiet, ${name} saves what it learned and writes it down here.`}
                    action={
                        <Button variant="primary" onClick={go(`/${agentId}/chat`).onSelect}>
                            Start a chat
                        </Button>
                    }
                />
            ) : (
                <>
                    {!running && lead && <p className="pb-16 type-small text-faint">{lead}</p>}
                    <Sections>{byDay(items).map(day)}</Sections>
                    {next && <LoadMore label="Show older" loading={loading} onLoad={() => void older()} className="justify-start!" />}
                </>
            )}
        </PageFrame>
    )
}

/** The parts that are there, with a middle dot between them. */
function line(parts: ReactNode[]): ReactNode {
    const there = parts.filter(Boolean)
    return there.map((part, i) => (
        <Fragment key={i}>
            {i > 0 && ' · '}
            {part}
        </Fragment>
    ))
}
