import { EntryList, EntryRow, LoadMore, Sigil, Skeleton, SortSelect } from '@vizier/design'
import { useCallback, useEffect, useRef, useState } from 'react'
import { useSearchParams } from 'react-router'
import { listAgentChanges, type AgentChange } from '../api/endpoints/agentChanges'
import { canEditAgent } from '../lib/access'
import { changeText, changesByDay, filterOptions } from '../lib/agentChanges'
import { assetSrc } from '../lib/fileUrls'
import { absoluteTime, clockTime } from '../lib/format'
import { PageEmpty, Section, Sections, useGo } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { useAgents } from '../stores/agents'
import { useSession } from '../stores/session'
import { toast } from '../stores/toasts'

/** Everything agents changed for the person, or on their agents. `?agent=` filters to one. */
export default function SettingsAgentChanges() {
    const [params, setParams] = useSearchParams()
    const selected = params.get('agent')
    const agents = useAgents((s) => s.agents)
    const go = useGo()
    const me = useSession((s) => s.user?.username)
    const [changes, setChanges] = useState<AgentChange[]>()
    // Every change seen here, so a deleted agent stays in the filter once it is the one chosen.
    const [seen, setSeen] = useState<AgentChange[]>([])
    const [next, setNext] = useState<string | null>()
    const [error, setError] = useState<string>()
    const [loading, setLoading] = useState(false)
    // The newest request wins: an older filter's answer must not land on the new one's list.
    const asked = useRef(0)

    const load = useCallback(
        async (before?: string) => {
            const turn = ++asked.current
            setLoading(true)
            if (!before) setChanges(undefined)
            try {
                const page = await listAgentChanges(selected ?? undefined, before)
                if (turn !== asked.current) return
                setChanges((c) => (before ? [...(c ?? []), ...page.items] : page.items))
                setSeen((s) => [...s, ...page.items])
                setNext(page.next)
                setError(undefined)
            } catch (e) {
                if (turn !== asked.current) return
                const message = e instanceof Error ? e.message : 'The list could not be loaded.'
                if (before) toast.error('Couldn’t load older changes', message)
                else setError(message)
            } finally {
                if (turn === asked.current) setLoading(false)
            }
        },
        [selected]
    )

    useEffect(() => {
        void load()
    }, [load])

    const row = (c: AgentChange) => {
        const agent = agents.find((a) => a.agent_id === c.agent_id)
        return (
            <EntryRow
                key={c.id}
                lead={<Sigil size="sm" agentId={c.agent_id} image={assetSrc(agent?.avatar_url)} className={c.agent_exists ? undefined : 'opacity-45'} />}
                name={<span data-agent={c.agent_id}>{c.agent_name}</span>}
                detail={changeText(c, me)}
                fact={
                    <time dateTime={c.at} title={absoluteTime(c.at)}>
                        {clockTime(c.at)}
                    </time>
                }
                off={!c.agent_exists}
                {...(agent && canEditAgent(agent) && go(`/${encodeURIComponent(c.agent_id)}/config`))}
            />
        )
    }

    return (
        <PageFrame
            title="Agent changes"
            width="column"
            actions={
                (selected || !!changes?.length) && (
                    <SortSelect
                        label="Agent"
                        value={selected ?? ''}
                        options={filterOptions(agents, seen, selected)}
                        onChange={(agent) => setParams(agent ? { agent } : {}, { replace: true })}
                    />
                )
            }
        >
            {error ? (
                <PageEmpty kind="error" title="Couldn’t load the changes" message={error} />
            ) : !changes ? (
                <Skeleton variant="sections" />
            ) : changes.length === 0 ? (
                <PageEmpty
                    icon="history"
                    title="Nothing yet"
                    message={`When an agent with Metavizier changes ${selected ? 'this agent' : 'one of your agents'}, it is listed here.`}
                />
            ) : (
                <>
                    <Sections>
                        {changesByDay(changes).map((day) => (
                            <Section key={day.title} title={day.title} sticky>
                                <EntryList aria-label={day.title}>{day.items.map(row)}</EntryList>
                            </Section>
                        ))}
                    </Sections>
                    {next && <LoadMore label="Load older" loading={loading} onLoad={() => void load(next)} />}
                </>
            )}
        </PageFrame>
    )
}
