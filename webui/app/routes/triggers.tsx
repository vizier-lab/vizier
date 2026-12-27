import { Button, EntryRow, Skeleton, Switch } from '@vizier/design'
import { useEffect, useState } from 'react'
import { Navigate, useNavigate, useParams, useSearchParams } from 'react-router'
import { listTriggers, triggerKinds, updateTrigger, type Trigger, type TriggerKind } from '../api/endpoints/triggers'
import { canManageTriggers, canPublishWebhooks } from '../lib/access'
import { count, relativeTime } from '../lib/format'
import { useHere, useReturnTo } from '../lib/returnTo'
import { byLastFired, kindOf, latest, stopped } from '../lib/triggers'
import { FindBar, FoldedGroup, Group, PageEmpty, PagedGroup, Section, Sections, hit, needsSearch, useGo, useListView } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { useAgents } from '../stores/agents'
import { toast } from '../stores/toasts'
import { useTriggers } from '../stores/triggers'

/** An agent's triggers: what waits for a person, what is on, and what is off. */
export default function Triggers() {
    const { agentId = '' } = useParams()
    const [params] = useSearchParams()
    // The address a notification carries: `?trigger=<slug>&run=<id>`.
    const asked = params.get('trigger')
    if (asked) {
        const run = params.get('run')
        return <Navigate replace to={`/${agentId}/triggers/${encodeURIComponent(asked)}${run ? `?run=${encodeURIComponent(run)}` : ''}`} />
    }
    return <TriggerList key={agentId} agentId={agentId} />
}

/** Why a trigger waits for a person, in a few words. */
function need(t: Trigger): string {
    if (t.awaiting_approval) return 'Set up by the agent'
    if (stopped(t)) return `Stopped after ${t.monitor!.failures} failed checks`
    return t.needs_attention ?? latest(t).label
}

function TriggerList({ agentId }: { agentId: string }) {
    const navigate = useNavigate()
    const here = useHere()
    const go = useGo()
    const view = useListView()
    const up = useReturnTo(`/${agentId}/triggers`)
    const agent = useAgents((s) => s.agents.find((a) => a.agent_id === agentId))
    const manages = !!agent && canManageTriggers(agent)
    const publishes = !!agent && canPublishWebhooks(agent)
    const version = useTriggers((s) => s.version[agentId] ?? 0)
    const [triggers, setTriggers] = useState<Trigger[] | null>(null)
    const [kinds, setKinds] = useState<TriggerKind[] | null>(null)
    const [error, setError] = useState<Error | null>(null)

    useEffect(() => {
        triggerKinds().then(setKinds, () => setKinds([]))
    }, [])
    useEffect(() => {
        const ctl = new AbortController()
        listTriggers(agentId, ctl.signal).then(
            (t) => {
                setTriggers(byLastFired(t))
                setError(null)
            },
            (e) => e?.name !== 'AbortError' && setError(e)
        )
        return () => ctl.abort()
    }, [agentId, version])

    const href = (t: Trigger) => `/${agentId}/triggers/${encodeURIComponent(t.slug)}`
    const create = (kind?: string) => navigate(`/${agentId}/triggers/new/edit${kind ? `?kind=${kind}` : ''}`, { state: here })

    const toggle = async (t: Trigger, on: boolean) => {
        try {
            await updateTrigger(agentId, t.slug, { is_active: on })
        } catch (e) {
            toast.error("Couldn't change the trigger", e instanceof Error ? e.message : undefined)
        }
        useTriggers.getState().changed(agentId)
    }

    const row = (t: Trigger) => {
        if (t.needs_person) {
            return (
                <EntryRow
                    key={t.slug}
                    name={t.title}
                    detail={need(t)}
                    action={<Button size="sm" onClick={() => go(href(t)).onSelect()}>{t.awaiting_approval && manages ? 'Review' : 'Open'}</Button>}
                    {...go(href(t))}
                />
            )
        }
        const now = latest(t)
        const worth = t.is_active && (now.state === 'retrying' || now.state === 'running')
        // Switching a webhook on opens its address, which needs its own permission.
        const locked = !!kindOf(kinds, t.kind)?.public && !publishes && !t.is_active
        return (
            <EntryRow
                key={t.slug}
                name={t.title}
                fact={worth ? now.label : t.last_fired_at ? relativeTime(t.last_fired_at) : 'Never ran'}
                tone={worth && now.state === 'retrying' ? 'waiting' : undefined}
                off={!t.is_active}
                action={<Switch checked={t.is_active} disabled={!manages || locked} aria-label={`${t.title} active`} onCheckedChange={(on) => void toggle(t, on)} />}
                {...go(href(t))}
            />
        )
    }

    const all = triggers ?? []
    const waiting = all.filter((t) => t.needs_person)
    const on = all.filter((t) => !t.needs_person && t.is_active)
    const off = all.filter((t) => !t.needs_person && !t.is_active)
    const page = view.all === 'on' ? { title: 'Triggers that are on', items: on } : view.all === 'off' ? { title: 'Triggers that are off', items: off } : undefined
    const crowded = needsSearch(all.length)

    return (
        <PageFrame
            title={page?.title ?? 'Triggers'}
            back={page ? { href: up, label: 'Triggers' } : undefined}
            width="column"
            actions={
                manages &&
                !page &&
                all.length > 0 && (
                    <Button variant="primary" icon="plus" onClick={() => create()}>
                        New trigger
                    </Button>
                )
            }
        >
            {error && !triggers ? (
                <PageEmpty kind="error" title="Couldn’t load the triggers" message={error.message} />
            ) : !triggers ? (
                <Skeleton variant="sections" />
            ) : triggers.length === 0 ? (
                <PageEmpty
                    kind="empty"
                    icon="zap"
                    title="No triggers yet"
                    message={`A trigger starts a run of ${agent?.name ?? agentId} when something happens, and sends you the reply.`}
                    action={
                        manages && (
                            <Button variant="primary" icon="plus" onClick={() => create()}>
                                New trigger
                            </Button>
                        )
                    }
                />
            ) : page || view.q ? (
                <>
                    <FindBar label={page ? 'Search these triggers' : 'Search triggers'} value={view.q} onValueChange={view.setQ} />
                    <PagedGroup label={page?.title ?? 'Triggers found'} items={(page?.items ?? all).filter((t) => hit(view.q, t.title, t.slug, t.instruction))} render={row} page={view.page} onPage={view.setPage} />
                </>
            ) : (
                <>
                    {crowded && <FindBar label="Search triggers" value={view.q} onValueChange={view.setQ} />}
                    <Sections>
                        {waiting.length > 0 && <Section title="Needs you"><Group label="Needs you" items={waiting} render={row} /></Section>}
                        {on.length > 0 && <Section title="On"><Group label="On" items={on} render={row} all={`/${agentId}/triggers?all=on`} /></Section>}
                        {off.length > 0 && (
                            <Section title="Off">
                                {crowded ? (
                                    <FoldedGroup summary={off.length === 1 ? '1 trigger' : `${count(off.length)} triggers`}>
                                        <Group label="Off" items={off} render={row} all={`/${agentId}/triggers?all=off`} />
                                    </FoldedGroup>
                                ) : (
                                    <Group label="Off" items={off} render={row} />
                                )}
                            </Section>
                        )}
                    </Sections>
                </>
            )}
        </PageFrame>
    )
}
