import { HomeRow, HomeSection } from '@vizier/design'
import { useState } from 'react'
import { assetSrc } from '../../lib/fileUrls'
import { useAgents } from '../../stores/agents'
import type { WaitingItem } from '../../api/endpoints/overview'
import { useHome, WAITING_SHOWN } from './useHome'

/** Waiting for you: three rows (two on a phone), then "N more". Gone when nothing waits. */
export function WaitingList({ waiting, phone }: { waiting?: WaitingItem[]; phone?: boolean }) {
    const agents = useAgents((s) => s.agents)
    const [more, setMore] = useState(false)
    if (!waiting?.length) return null
    const limit = phone ? WAITING_SHOWN.phone : WAITING_SHOWN.desktop
    const shown = more ? waiting : waiting.slice(0, limit)
    const rest = waiting.length - shown.length
    return (
        <HomeSection
            title="Waiting for you"
            footer={
                rest > 0 && (
                    <button type="button" onClick={() => setMore(true)} className="self-start py-8 type-small text-faint hover:text-fg">
                        {`${rest} more`}
                    </button>
                )
            }
        >
            {shown.map((w) => {
                const agent = agents.find((a) => a.agent_id === w.agent_id)
                return (
                    <HomeRow
                        key={`${w.kind}:${w.agent_id}:${w.href}:${w.title}`}
                        agentId={w.agent_id}
                        agentName={agent?.name ?? w.agent_id}
                        imageSrc={assetSrc(agent?.avatar_url)}
                        title={w.title}
                        meta={w.detail ?? undefined}
                        failed={w.kind === 'failed'}
                        href={w.href}
                    />
                )
            })}
        </HomeSection>
    )
}

/** The list with its own reading, for the phone's Home. */
export function WaitingSection({ phone }: { phone?: boolean }) {
    const { waiting } = useHome()
    return <WaitingList waiting={waiting} phone={phone} />
}
