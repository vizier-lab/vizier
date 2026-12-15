import { Button, EntryRow, KeyValueList, LoadMore, NightStrip, SettingsFold, Skeleton, TextLink } from '@vizier/design'
import { useCallback, useEffect, useRef, useState } from 'react'
import { useParams, useSearchParams } from 'react-router'
import { dreamCycles, dreamNights, dreamStatus, triggerDream, type DreamChange, type DreamCycle, type DreamNight, type DreamStatus } from '../api/endpoints/dream'
import { useAgentAllows } from '../lib/access'
import { changeHref, changeKind, cycleText, cycleTitle, nightDate, nightHint } from '../lib/dreams'
import { absoluteTime, cost } from '../lib/format'
import { Group, PageEmpty, Section, Sections, useGo } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { toast } from '../stores/toasts'

const POLL_MS = 3000
/** How many changes of a night show before the rest are asked for. */
const FIRST = 5

/** What the agent does with its nights: what each dream read, and what it changed in memory. */
export default function AgentDream() {
    const { agentId = '' } = useParams()
    return <Dreams key={agentId} agentId={agentId} />
}

function Dreams({ agentId }: { agentId: string }) {
    const go = useGo()
    const edits = useAgentAllows(agentId, 'edit_config')
    const [params, setParams] = useSearchParams()
    const [nights, setNights] = useState<DreamNight[]>([])
    const [unattributed, setUnattributed] = useState(0)
    const [cycles, setCycles] = useState<DreamCycle[] | null>(null)
    const [error, setError] = useState<string>()
    const [next, setNext] = useState<string | null>(null)
    const [status, setStatus] = useState<DreamStatus | null>(null)
    const [loading, setLoading] = useState(false)
    /** The night to bring into view as soon as it is in the list. */
    const wanted = useRef(params.get('cycle'))

    const refresh = useCallback(async () => {
        const [n, c, s] = await Promise.allSettled([dreamNights(agentId), dreamCycles(agentId), dreamStatus(agentId)])
        if (n.status === 'fulfilled') (setNights(n.value.nights), setUnattributed(n.value.unattributed))
        if (c.status === 'fulfilled') {
            const { cycles: newest, next } = c.value
            // Older nights already loaded stay: following a running dream must not fold the list.
            setCycles((have) => [...newest, ...(have ?? []).filter((x) => !newest.some((y) => y.cycle_id === x.cycle_id))])
            setNext((was) => was ?? next)
            setError(undefined)
        } else setError(c.reason instanceof Error ? c.reason.message : 'Try again in a moment.')
        if (s.status === 'fulfilled') setStatus(s.value)
    }, [agentId])
    useEffect(() => void refresh(), [refresh])

    // While a dream runs, follow it.
    const running = status?.status !== undefined && status.status !== 'idle'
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
            toast.error("Couldn't start a dream", e instanceof Error ? e.message : undefined)
        }
    }

    const older = useCallback(async () => {
        if (!next) return
        setLoading(true)
        try {
            const page = await dreamCycles(agentId, next)
            setCycles((c) => [...(c ?? []), ...page.cycles])
            // An empty string, not null: a refresh must not start the list over once it is all here.
            setNext(page.next ?? '')
        } catch (e) {
            toast.error("Couldn't load older nights", e instanceof Error ? e.message : undefined)
        } finally {
            setLoading(false)
        }
    }, [agentId, next])

    const reach = useCallback(() => {
        if (!wanted.current) return
        const at = document.getElementById(wanted.current)
        if (at) {
            wanted.current = null
            at.scrollIntoView({ block: 'start', behavior: 'smooth' })
        } else if (next) void older() // Further back than what is loaded.
    }, [next, older])
    useEffect(reach, [reach, cycles])

    const show = (cycleId: string) => {
        wanted.current = cycleId
        reach()
        setParams({ cycle: cycleId }, { replace: true })
    }

    const now = (primary?: boolean) => (
        <Button variant={primary ? 'primary' : 'secondary'} icon="dreams" loading={running} onClick={() => void dreamNow()}>
            {running ? 'Dreaming…' : 'Dream now'}
        </Button>
    )
    const last = cycles?.find((c) => c.state !== 'running' && c.cost_usd != null)
    const upcoming = running ? 'Dreaming now' : status?.next_dream ? `Next dream ${absoluteTime(status.next_dream)}` : 'No dream planned'

    return (
        <PageFrame title="Dreams" width="column" actions={!!cycles?.length && now()}>
            {error && !cycles ? (
                <PageEmpty kind="error" title="Couldn’t load the dreams" message={error} />
            ) : !cycles ? (
                <Skeleton lines={6} />
            ) : cycles.length === 0 ? (
                <PageEmpty
                    kind="empty"
                    icon="dreams"
                    title={running ? 'Its first dream is running' : 'No dreams yet'}
                    message={status?.next_dream ? `The first one runs ${absoluteTime(status.next_dream)}, or you can start one now.` : 'In a dream the agent rereads its conversations and tidies its memory.'}
                    action={now(true)}
                />
            ) : (
                <>
                    {nights.length > 0 && (
                        <NightStrip
                            className="pb-24"
                            nights={nights.map((n) => ({ memories: n.memories, core: n.core, live: n.state === 'running', failed: n.state === 'failed', hint: nightHint(n) }))}
                            from={nightDate(nights[0].date)}
                            to={upcoming}
                            onSelectNight={(i) => nights[i].cycle_id && show(nights[i].cycle_id)}
                        />
                    )}
                    <Sections>
                        {cycles.map((c) => (
                            <Section key={c.cycle_id} id={c.cycle_id} title={cycleTitle(c.started_at)} description={cycleText(c)}>
                                <Cycle agentId={agentId} cycle={c} />
                            </Section>
                        ))}
                    </Sections>
                    {next && <LoadMore label="Show older" loading={loading} onLoad={() => void older()} className="justify-start!" />}
                    <SettingsFold label="About dreaming" summary={last ? `Last one cost ${cost(last.cost_usd!)}` : undefined} className="mt-16">
                        <KeyValueList
                            items={[
                                { label: 'Model', value: status?.dream_model ? <span className="type-mono-sm">{[status.dream_provider, status.dream_model].filter(Boolean).join(' / ')}</span> : 'The agent’s own' },
                                { label: 'May change', value: 'Its memory, Core included. Nothing else.' },
                            ]}
                        />
                        {unattributed > 0 && (
                            <p className="type-small text-faint">
                                {unattributed} older change{unattributed === 1 ? '' : 's'} can’t be placed on a night: {unattributed === 1 ? 'it was' : 'they were'} made before nights were kept.
                            </p>
                        )}
                        {edits && (
                            <TextLink className="self-start" onClick={go(`/${agentId}/config`).onSelect}>
                                Change it in Config
                            </TextLink>
                        )}
                    </SettingsFold>
                </>
            )}
        </PageFrame>
    )
}

/** What one dream changed. */
function Cycle({ agentId, cycle: c }: { agentId: string; cycle: DreamCycle }) {
    const go = useGo()
    const row = (ch: DreamChange) => {
        const name = ch.path?.replace(/\.md$/, '') ?? 'soul'
        // What a dream removed has no page to open.
        const link = ch.kind === 'removed' ? {} : go(changeHref(agentId, ch))
        return <EntryRow key={`${ch.bundle}/${ch.path}/${ch.seq}`} name={name} detail={ch.kind === 'core' ? undefined : ch.bundle} fact={changeKind(ch)} {...link} />
    }
    const none = c.changes.length === 0
    return (
        <>
            {c.state === 'failed' && <p className="type-ui text-failed-text">Stopped before it finished.</p>}
            {c.state === 'running' && <p className="type-ui text-muted">Dreaming now.</p>}
            {none && c.state === 'complete' && <p className="type-ui text-faint">Nothing to change.</p>}
            {!none && <Group label="Changes" items={c.changes} render={row} first={FIRST} />}
            {c.more > 0 && <p className="type-small text-faint">And {c.more} more, not listed.</p>}
        </>
    )
}
