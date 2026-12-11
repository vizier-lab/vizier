import { EmptyState, ListItem, LoadMore, Sigil, Skeleton, SortSelect } from '@vizier/design'
import { useCallback, useEffect, useRef, useState } from 'react'
import { useSearchParams } from 'react-router'
import { listAgentChanges, type AgentChange } from '../api/endpoints/agentChanges'
import { changeText, filterOptions } from '../lib/agentChanges'
import { assetSrc } from '../lib/fileUrls'
import { absoluteTime, relativeTime } from '../lib/format'
import { SettingsFrame } from '../screens/shared/SettingsFrame'
import { useAgents } from '../stores/agents'
import { useSession } from '../stores/session'
import { toast } from '../stores/toasts'

/** Everything agents changed for the person, or on their agents. `?agent=` filters to one. */
export default function SettingsAgentChanges() {
    const [params, setParams] = useSearchParams()
    const selected = params.get('agent')
    const agents = useAgents((s) => s.agents)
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

    return (
        <SettingsFrame
            width="wide"
            title="Agent changes"
            description="Made by an agent with Metavizier, for you or on your agents."
            actions={
                <SortSelect
                    label="Agent"
                    value={selected ?? ''}
                    options={filterOptions(agents, seen, selected)}
                    onChange={(agent) => setParams(agent ? { agent } : {}, { replace: true })}
                />
            }
        >
            {error ? (
                <EmptyState kind="error" title="Couldn’t load the changes" message={error} />
            ) : !changes ? (
                <Skeleton variant="lines" lines={5} />
            ) : changes.length === 0 ? (
                <EmptyState
                    icon="history"
                    title="Nothing yet"
                    message={`When an agent with Metavizier changes ${selected ? 'this agent' : 'one of your agents'}, it is listed here.`}
                />
            ) : (
                <div>
                    <ul aria-label="Agent changes" className="divide-y divide-border border-y border-border">
                        {changes.map((c) => (
                            <li key={c.id}>
                                <ListItem
                                    shape="bare"
                                    align="start"
                                    className="py-12!"
                                    leading={<Sigil agentId={c.agent_id} image={assetSrc(agents.find((a) => a.agent_id === c.agent_id)?.avatar_url)} />}
                                    title={
                                        <>
                                            {c.agent_name}
                                            {!c.agent_exists && <span className="ml-8 type-small text-faint">deleted</span>}
                                        </>
                                    }
                                    subtitle={<span className="type-small text-muted">{changeText(c, me)}</span>}
                                    meta={
                                        <time dateTime={c.at} title={absoluteTime(c.at)}>
                                            {relativeTime(c.at)}
                                        </time>
                                    }
                                />
                            </li>
                        ))}
                    </ul>
                    {next && <LoadMore label="Load older" loading={loading} onLoad={() => void load(next)} />}
                </div>
            )}
        </SettingsFrame>
    )
}
