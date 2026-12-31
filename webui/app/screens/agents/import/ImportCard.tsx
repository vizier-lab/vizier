import { AgentFileCard, AgentPortrait, SigilProfilesProvider } from '@vizier/design'
import type { ReactNode } from 'react'
import type { AgentFacts } from '../../../lib/agentFacts'
import type { AgentForm } from '../../../lib/agentForm'
import { assetSrc } from '../../../lib/fileUrls'
import { useModelNames } from '../../../lib/modelNames'
import { useImportDrop } from '../../../lib/importDrop'
import type { HeldImport } from '../../../lib/importDraft'
import { useMobile } from '../../../lib/useMobile'

type Props = {
    stage: HeldImport['stage']
    /** The agent as it would be created, once the file was read. */
    form?: AgentForm
    /** What it can do, from the file's choices so far. */
    facts?: AgentFacts
    /** Its face hasn't been shown yet: it comes through the card's dots. */
    arriving?: boolean
    onArrived?: () => void
    children: ReactNode
}

/** The file's card beside a step: its back while it is read, then who is in it. A phone has no room for it. */
export function BesideCard({ stage, form, facts, arriving, onArrived, children }: Props) {
    const phone = useMobile()
    // The card that was held is still on its way here.
    const landing = useImportDrop((s) => s.landing !== null)
    const names = useModelNames(form?.provider, form?.model)
    if (phone || stage === 'none') return children
    const id = form?.agentId ?? ''
    const read = stage === 'ready' && !!form && !landing
    return (
        <div className="flex items-start gap-32">
            <div data-import-card className="sticky mt-24 shrink-0" style={{ top: 'calc(var(--page-top, 0px) + var(--vz-space-24))', visibility: landing ? 'hidden' : undefined }}>
                <AgentFileCard
                    state={read ? 'read' : stage === 'failed' ? 'failed' : 'reading'}
                    arriving={arriving}
                    onArrived={onArrived}
                    portrait={
                        form && (
                            <SigilProfilesProvider profiles={{ [id]: form.profile }}>
                                <AgentPortrait
                                    agentId={id}
                                    name={form.name}
                                    imageSrc={assetSrc(form.avatarUrl)}
                                    description={form.description.trim() || undefined}
                                    model={names.label}
                                    capabilities={facts?.capabilities}
                                    managesAgents={facts?.managesAgents}
                                />
                            </SigilProfilesProvider>
                        )
                    }
                />
            </div>
            <div className="min-w-0 flex-1">{children}</div>
        </div>
    )
}
