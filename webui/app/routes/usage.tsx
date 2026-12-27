import { DayBars, EntryList, EntryRow, FilterTabs, KeyValueList, MenuItem, Meter, MoreMenu, Notice, SettingsFold, Skeleton, TextLink } from '@vizier/design'
import { useEffect, useMemo, useState } from 'react'
import { useParams } from 'react-router'
import { conversationUsage, usageReport, type Activity, type Breakdown, type ConversationUsage, type CostlyConversation, type ModelRowDto, type UsageKind, type UsageReport } from '../api/endpoints/usage'
import { abbreviate, absoluteTime, cost, count } from '../lib/format'
import { ACTIVITY_LABEL, KIND_LABEL, alternativesTitle, amountOf, dailyBars, formatUnits, isFree, partName, priceNote, rangeDates, shareOf, unpricedMedia, versusPrevious, type Dimension, type Measure } from '../lib/usage'
import { Group, PageEmpty, Section, Sections } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { SidePanel } from '../screens/shared/SidePanel'
import { toast } from '../stores/toasts'

const DIMENSIONS: { value: Dimension; label: string }[] = [
    { value: 'activity', label: 'Activity' },
    { value: 'kind', label: 'Kind of call' },
    { value: 'channel', label: 'Channel' },
    { value: 'model', label: 'Model' },
]
/** How many rows of a breakdown show before the rest are asked for. */
const FIRST = 5

const usd = (n?: number | null) => (n == null ? '–' : cost(n))
const shortDay = (date: string) => new Date(`${date}T00:00:00`).toLocaleDateString('en-US', { month: 'short', day: 'numeric' })

/** What the agent cost: one sentence, a bar a day, and where it went. */
export default function Usage() {
    const { agentId = '' } = useParams()
    const [range, setRange] = useState<'7' | '30'>('30')
    const [report, setReport] = useState<UsageReport | null>(null)
    const [error, setError] = useState<string>()
    const dates = useMemo(() => rangeDates(range, new Date()), [range])

    useEffect(() => {
        let live = true
        setReport(null)
        setError(undefined)
        usageReport(agentId, dates.start, dates.end).then(
            (r) => live && setReport(r),
            (e) => live && setError(e instanceof Error ? e.message : 'Try again in a moment.')
        )
        return () => {
            live = false
        }
    }, [agentId, dates])

    return (
        <PageFrame
            title="Usage"
            width="column"
            actions={
                <FilterTabs
                    aria-label="Range"
                    value={range}
                    onChange={setRange}
                    options={[
                        { value: '7', label: '7 days' },
                        { value: '30', label: '30 days' },
                    ]}
                />
            }
        >
            {error ? (
                <PageEmpty kind="error" title="Couldn’t load usage" message={error} />
            ) : !report ? (
                <Skeleton variant="sections" />
            ) : report.summary.calls === 0 ? (
                <PageEmpty icon="usage" title={`No calls in the last ${range} days`} message="Every call this agent makes to a model is counted here: chats, tasks, dreams, images, speech and memory search." />
            ) : (
                <Report agentId={agentId} report={report} days={range} dates={dates} />
            )}
        </PageFrame>
    )
}

function Report({ agentId, report, days, dates }: { agentId: string; report: UsageReport; days: string; dates: { start: Date; end: Date } }) {
    const [by, setBy] = useState<Dimension>('activity')
    const [picked, setPicked] = useState<string | null>(null)
    const s = report.summary
    // A report with no known prices still says how much was used.
    const measure: Measure = s.cost_usd != null ? 'cost' : 'tokens'
    const say = measure === 'cost' ? cost : (n: number) => `${abbreviate(n)} tokens`
    const total = measure === 'cost' ? s.cost_usd! : s.tokens
    const before = measure === 'cost' ? report.previous?.cost_usd : report.previous?.tokens

    const rows: Breakdown[] = { activity: report.by_activity, kind: report.by_kind ?? [], channel: report.by_place, model: report.by_model }[by]
    const sorted = [...rows].sort((a, b) => amountOf(b, measure) - amountOf(a, measure))
    // Only these two are counted by day, so only they can be shown in the bars.
    const pickable = by === 'activity' || by === 'kind'
    const pick = pickable && picked ? { by, key: picked, name: partName(by, picked) } : undefined
    const bars = dailyBars(report.daily, measure, pick)
    const highest = Math.max(...bars.map((b) => b.value))

    const row = (r: Breakdown) => {
        const model = by === 'model' ? (r as ModelRowDto) : null
        const note = model ? priceNote(model.price_source, { borrowedFrom: model.borrowed_from, alternatives: model.price_alternatives, sources: report.sources }) : undefined
        const detail = [r.detail, model?.kind && model.kind !== 'text' ? KIND_LABEL[model.kind] : undefined, formatUnits(r.units), note].filter(Boolean).join(' · ')
        return (
            <EntryRow
                key={r.key}
                mono={by === 'model'}
                name={pickable ? partName(by, r.key, r.label) : r.label}
                detail={detail ? <span title={alternativesTitle(model?.price_alternatives, report.sources)}>{detail}</span> : undefined}
                selected={pick?.key === r.key}
                onSelect={pickable ? () => setPicked((p) => (p === r.key ? null : r.key)) : undefined}
                fact={
                    <span className="flex items-center gap-12">
                        <span className="tabular-nums text-fg">{measure === 'tokens' ? abbreviate(r.tokens) : isFree(model?.price_source) ? 'Free' : usd(r.cost_usd)}</span>
                        <Meter share={shareOf(rows, r, measure)} className="w-100" />
                    </span>
                }
            />
        )
    }

    const media = unpricedMedia(report.unpriced.units)
    return (
        <>
            <p className="pb-24 type-heading text-fg">
                {say(total)} in the last {days} days. <span className="text-muted">{versusPrevious(total, before, days)}</span>
            </p>
            <DayBars
                className="pb-24"
                aria-label={measure === 'cost' ? 'Estimated cost per day' : 'Tokens per day'}
                days={bars}
                format={say}
                partName={pick?.name}
                from={report.daily[0] && shortDay(report.daily[0].date)}
                note={pick ? `${pick.name} at the foot of each bar` : `Highest day ${say(highest)}`}
                to="Today"
            />
            <Sections>
                <Section
                    title="Where it went"
                    description={
                        <span className="flex items-center gap-4">
                            By {DIMENSIONS.find((d) => d.value === by)!.label.toLowerCase()}
                            <MoreMenu label="Break down by" icon="chevron-down" size="sm">
                                {DIMENSIONS.map((d) => (
                                    <MenuItem key={d.value} role="menuitemradio" label={d.label} selected={by === d.value} onClick={() => (setBy(d.value), setPicked(null))} />
                                ))}
                            </MoreMenu>
                        </span>
                    }
                >
                    <Group key={by} label="Where it went" items={sorted} render={row} first={FIRST} />
                    {report.unpriced.models.length > 0 && (
                        <p className="type-small text-faint">
                            No known price for {report.unpriced.models.join(', ')}: {[report.unpriced.tokens > 0 ? `${count(report.unpriced.tokens)} tokens` : null, media].filter(Boolean).join(' and ')} are counted but not priced.
                        </p>
                    )}
                </Section>
                {report.costliest.length > 0 && <Costliest agentId={agentId} rows={report.costliest} dates={dates} />}
                <Section title="Details">
                    <div className="-my-8 flex flex-col">
                        <SettingsFold label="Tokens, calls and cache" summary={s.calls === 1 ? '1 call' : `${count(s.calls)} calls`}>
                            <KeyValueList
                                items={[
                                    { label: 'Tokens', value: `${abbreviate(s.input_tokens)} in, ${abbreviate(s.output_tokens)} out` },
                                    { label: 'Read from cache', value: s.cache_hit_rate != null ? `${Math.round(s.cache_hit_rate * 100)}%` : 'Not known' },
                                    { label: 'Spent on failed turns', value: s.failed.turns === 0 ? 'Nothing' : `${usd(s.failed.cost_usd)}, ${count(s.failed.turns)} turn${s.failed.turns === 1 ? '' : 's'}` },
                                ]}
                            />
                        </SettingsFold>
                        <SettingsFold label="How costs are estimated">
                            <p className="max-w-[60ch] type-ui-para text-muted">
                                From the provider’s own price list where it publishes one, then Vizier’s, then models.dev. A model priced at another provider says it is borrowed. Models on this machine are free, and subscription use is included.
                            </p>
                        </SettingsFold>
                    </div>
                </Section>
            </Sections>
        </>
    )
}

/** The conversations and runs that cost the most; one opens its calls beside the page. */
function Costliest({ agentId, rows, dates }: { agentId: string; rows: CostlyConversation[]; dates: { start: Date; end: Date } }) {
    const [open, setOpen] = useState<{ row: CostlyConversation; usage: ConversationUsage | null } | null>(null)
    const show = async (row: CostlyConversation) => {
        setOpen({ row, usage: null })
        const still = (o: typeof open) => o?.row === row
        try {
            const usage = await conversationUsage(agentId, row, dates.start, dates.end)
            setOpen((o) => (still(o) ? { row, usage } : o))
        } catch (e) {
            toast.error("Couldn't load its usage", e instanceof Error ? e.message : undefined)
            setOpen((o) => (still(o) ? null : o))
        }
    }
    const usage = open?.usage
    return (
        <Section title="Costliest" description="Conversations and runs.">
            <EntryList aria-label="Costliest">
                {rows.map((c) => (
                    <EntryRow
                        key={`${c.channel}/${c.topic ?? ''}`}
                        name={c.label}
                        detail={ACTIVITY_LABEL[c.activity as Activity]}
                        fact={<span className="tabular-nums">{c.cost_usd != null ? cost(c.cost_usd) : `${abbreviate(c.tokens)} tokens`}</span>}
                        selected={open?.row === c}
                        onSelect={() => void show(c)}
                    />
                ))}
            </EntryList>
            <SidePanel open={open !== null} title={open?.row.label ?? ''} onClose={() => setOpen(null)}>
                <div className="flex flex-col gap-24">
                    {!usage ? (
                        <Skeleton variant="lines" lines={5} />
                    ) : (
                        <>
                            {usage.insight && <Notice tone="info" title="Worth a look">{usage.insight}</Notice>}
                            <KeyValueList
                                items={[
                                    { label: 'Estimated cost', value: usd(usage.summary.cost_usd) },
                                    { label: 'Tokens', value: count(usage.summary.tokens) },
                                    { label: 'Calls', value: count(usage.summary.calls) },
                                    { label: 'Failed turns', value: usage.summary.failed.turns },
                                ]}
                            />
                            <ul aria-label="Calls" className="flex flex-col divide-y divide-border border-t border-border">
                                {usage.calls.map((c, i) => {
                                    const media = c.kind && c.kind !== 'text' ? [KIND_LABEL[c.kind as UsageKind], formatUnits(c.units), c.variant].filter(Boolean).join(' ') : null
                                    return (
                                        <li key={i} className="flex flex-col gap-2 py-10">
                                            <span className="flex items-baseline gap-12">
                                                <span className="min-w-0 flex-1 type-ui text-fg [overflow-wrap:anywhere]">{c.model}</span>
                                                <span className="shrink-0 type-small tabular-nums text-muted">{usd(c.cost_usd)}</span>
                                            </span>
                                            <span className="type-small tabular-nums text-faint">
                                                {[absoluteTime(c.at), media, `${count(c.input_tokens)} in, ${count(c.output_tokens)} out`].filter(Boolean).join(' · ')}
                                                {c.failed && <span className="text-failed-text"> · failed</span>}
                                            </span>
                                        </li>
                                    )
                                })}
                            </ul>
                            {usage.more > 0 && <p className="type-small text-faint">And {usage.more} more calls.</p>}
                            {usage.link && <TextLink href={usage.link.path} arrow="forward">Open the conversation</TextLink>}
                        </>
                    )}
                </div>
            </SidePanel>
        </Section>
    )
}
