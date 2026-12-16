import { HomeRow, Icon, SearchField } from '@vizier/design'
import { useState } from 'react'
import { useNavigate } from 'react-router'
import { agentState } from '../../api/endpoints/agents'
import { assetSrc } from '../../lib/fileUrls'
import { useAgents } from '../../stores/agents'
import { UNDER_BAR } from '../shared/TopOverlay'

/** Every agent the person can use, searchable, each opening its chat. */
export function AllAgents({ onBack }: { onBack: () => void }) {
    const navigate = useNavigate()
    const agents = useAgents((s) => s.agents)
    const health = useAgents((s) => s.health)
    const [query, setQuery] = useState('')
    const q = query.trim().toLowerCase()
    const shown = agents.filter((a) => !q || a.name.toLowerCase().includes(q) || a.agent_id.includes(q))
    return (
        <div className={`flex min-h-0 flex-1 flex-col overflow-y-auto ${UNDER_BAR}`}>
            <div className="mx-auto flex w-full max-w-760 flex-col gap-16 px-32 pt-24 pb-32 max-sm:px-20">
                <button type="button" onClick={onBack} className="inline-flex items-center gap-4 self-start type-small text-faint hover:text-fg hover:underline">
                    <Icon name="chevron-left" size={13} />
                    Home
                </button>
                <SearchField aria-label="Search agents" placeholder="Search agents" value={query} onValueChange={setQuery} count={`${agents.length}`} autoFocus />
                {shown.length === 0 ? (
                    <p className="type-small text-faint">No agent by that name.</p>
                ) : (
                    <ul className="-mx-10 flex flex-col">
                        {shown.map((a) => {
                            const state = agentState(health[a.agent_id])
                            return (
                                <HomeRow
                                    key={a.agent_id}
                                    agentId={a.agent_id}
                                    agentName={a.name}
                                    imageSrc={assetSrc(a.avatar_url)}
                                    title={a.name}
                                    working={state === 'running'}
                                    failed={state === 'failed'}
                                    meta={state === 'failed' ? 'Failed' : undefined}
                                    href={`/${a.agent_id}/chat`}
                                    onClick={(e) => {
                                        e.preventDefault()
                                        navigate(`/${a.agent_id}/chat`)
                                    }}
                                />
                            )
                        })}
                    </ul>
                )}
            </div>
        </div>
    )
}
