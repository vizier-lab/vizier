import { EntryList, EntryRow, LoadMore, SettingsFold, Skeleton, TextLink } from '@vizier/design'
import { useCallback, useEffect, useState } from 'react'
import { ApiError } from '../../api/client'
import { PAGE, triggerEvents, triggerRun, triggerRuns, type TriggerEvent, type TriggerRun, type TriggerRunDetail } from '../../api/endpoints/triggers'
import { absoluteTime, duration } from '../../lib/format'
import { replyText } from '../../lib/messages'
import { eventReason, outcome, payloadLine, runLabel } from '../../lib/triggers'
import { toast } from '../../stores/toasts'
import { Section } from '../shared/Entries'
import { Markdown } from '../shared/Markdown'

/** A newest-first list read page by page; a full page means there may be more. */
function usePages<T>(load: (before?: T) => Promise<T[]>, version: number) {
    const [items, setItems] = useState<T[] | null>(null)
    const [more, setMore] = useState(false)
    const [loading, setLoading] = useState(false)
    const read = useCallback(
        async (before?: T) => {
            setLoading(true)
            try {
                const page = await load(before)
                setItems((have) => (before ? [...(have ?? []), ...page] : page))
                setMore(page.length === PAGE)
            } catch (e) {
                // A trigger deleted under this list isn't a failed load: the page says it is gone.
                const gone = e instanceof ApiError && e.status === 404
                if (!gone) toast.error("Couldn't load what happened", e instanceof Error ? e.message : undefined)
                setItems((have) => have ?? [])
            } finally {
                setLoading(false)
            }
        },
        [load]
    )
    useEffect(() => void read(), [read, version])
    return { items, more, loading, next: () => items?.length && void read(items[items.length - 1]) }
}

const ran = (r: TriggerRun) => (r.finished_at ? duration(Date.parse(r.finished_at) - Date.parse(r.started_at)) : undefined)

/** Everything that came in, and what became of it. A row opens to say why, and what it carried. */
export function Events({ agentId, slug, version, onRun }: { agentId: string; slug: string; version: number; onRun: (id: number) => void }) {
    const load = useCallback((before?: TriggerEvent) => triggerEvents(agentId, slug, before), [agentId, slug])
    const { items, more, loading, next } = usePages(load, version)
    if (!items) return <Skeleton variant="rows" lines={3} />
    if (items.length === 0) return <p className="type-small text-faint">Nothing has happened yet.</p>
    return (
        <div className="flex flex-col gap-12">
            <EntryList aria-label="Events" className="mt-0">
                {items.map((e) => {
                    const o = outcome(e)
                    return (
                        <EntryRow key={e.id} name={absoluteTime(e.received_at)} fact={o.label} tone={o.tone === 'failed' ? 'failed' : o.tone === 'retrying' ? 'waiting' : undefined}>
                            <div className="flex flex-col gap-8">
                                <p className="type-small text-muted">{eventReason(e)}</p>
                                <p className="type-mono-sm break-words text-faint">{payloadLine(e.payload)}</p>
                                {e.run_id && <TextLink className="self-start" onClick={() => onRun(e.run_id!)}>Show its run</TextLink>}
                            </div>
                        </EntryRow>
                    )
                })}
            </EntryList>
            {more && <LoadMore label="Load older" loading={loading} onLoad={next} className="justify-start! py-0!" />}
            <p className="type-small text-faint">What each event carried is deleted after 3 days.</p>
        </div>
    )
}

/** A trigger's runs, newest first. */
export function useRuns(agentId: string, slug: string, version: number) {
    const load = useCallback((before?: TriggerRun) => triggerRuns(agentId, slug, before), [agentId, slug])
    return usePages(load, version)
}

/** The runs under the report: each one shows what it reported. */
export function RunList({ runs, selected, onSelect }: { runs: ReturnType<typeof useRuns>; selected: number | null; onSelect: (id: number) => void }) {
    const { items, more, loading, next } = runs
    if (!items?.length) return null
    return (
        <Section title="Runs">
            <EntryList aria-label="Runs">
                {items.map((r) => {
                    const wrong = r.state === 'no_response' || r.state === 'interrupted'
                    return <EntryRow key={r.id} name={absoluteTime(r.started_at)} detail={r.quiet_note ? runLabel(r) : undefined} fact={wrong || r.state === 'running' ? runLabel(r) : ran(r)} tone={wrong ? 'failed' : undefined} selected={selected === r.id} onSelect={() => onSelect(r.id)} />
                })}
            </EntryList>
            {more && <LoadMore label="Show older" loading={loading} onLoad={next} className="justify-start! pb-0!" />}
        </Section>
    )
}

/** What one run reported, and the events it was given. */
export function RunReport({ agentId, slug, id, latest, version }: { agentId: string; slug: string; id: number; latest: boolean; version: number }) {
    const [detail, setDetail] = useState<TriggerRunDetail | null | undefined>(undefined)
    useEffect(() => setDetail(undefined), [id])
    // A newer version reads the run again without blanking what is shown.
    useEffect(() => {
        let live = true
        triggerRun(agentId, slug, id)
            .then((d) => live && setDetail(d))
            .catch(() => live && setDetail(null))
        return () => {
            live = false
        }
    }, [agentId, slug, id, version])

    const title = latest ? 'Last report' : 'Report'
    if (detail === undefined) return <Section title={title}><Skeleton variant="lines" lines={4} /></Section>
    if (detail === null) return <Section title={title}><p className="type-ui text-muted">This run isn’t there. It may have been deleted.</p></Section>
    const { run, events, history } = detail
    const reply = [...history].reverse().find((h) => h.content.Response && replyText(h.content.Response.content))
    const answer = reply ? replyText(reply.content.Response!.content) : null
    return (
        <Section title={title} description={[absoluteTime(run.started_at), ran(run)].filter(Boolean).join(', ')}>
            {run.state === 'interrupted' && <p className="type-ui text-failed-text">It was cut off before it finished.</p>}
            {run.quiet_note ? (
                <p className="type-ui-para text-muted">{run.quiet_note}</p>
            ) : answer ? (
                <Markdown size="document" entities={agentId}>{answer}</Markdown>
            ) : (
                <p className="type-ui text-muted">{run.state === 'running' ? 'It is working.' : 'This run reported nothing.'}</p>
            )}
            {events.length > 0 && (
                <SettingsFold label="What started it" summary={events.length === 1 ? '1 event' : `${events.length} events`}>
                    {events.map((e) => (
                        <div key={e.id} className="flex min-w-0 flex-col gap-2">
                            <span className="type-small text-soft">
                                {absoluteTime(e.received_at)}
                                {(e.untriaged || e.reason) && `: ${eventReason(e)}`}
                            </span>
                            <span className="type-mono-sm break-words text-faint">{payloadLine(e.payload)}</span>
                        </div>
                    ))}
                </SettingsFold>
            )}
        </Section>
    )
}
