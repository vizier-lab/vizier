import { Button, ChoicePick, Dialog, EmptyState, Switch, UsagePopover } from '@vizier/design'
import { useState, type ReactNode } from 'react'
import type { UsingAgent } from '../../../api/endpoints/installIntegrations'
import { usageText, usageTitle, type Question } from '../../../lib/installIntegrations'
import { AVAILABILITY, availabilityTone, type Availability } from '../../../lib/policy'
import { PageFrame } from '../../shared/PageFrame'

/** What someone gets who followed a link here without the permission. */
export function NoAccess({ title, message }: { title: string; message?: string }) {
    return (
        <PageFrame title={title} width="narrow">
            <EmptyState
                icon="shield"
                title="You can’t open this page"
                message={message ?? 'Your role doesn’t include setting up connections for everyone. You can still manage those of your own agents.'}
            />
        </PageFrame>
    )
}

export function LoadFailed({ what, onRetry }: { what: string; onRetry: () => void }) {
    return (
        <EmptyState
            kind="error"
            title={`Couldn’t load ${what}`}
            message="Nothing has changed for your agents. Check that Vizier is running, then try again."
            action={<Button onClick={onRetry}>Try again</Button>}
        />
    )
}

type UsageProps = {
    agents: UsingAgent[]
    on: boolean
    /** "Shell", "their own servers". */
    what: string
    /** The agent page that shows it. */
    page: 'channels' | 'addons' | 'mcp'
}

/** "3 agents", opening the list of them. */
export function Usage({ agents, on, what, page }: UsageProps) {
    const label = usageText({ agents, on })
    if (!agents.length) return <span className="text-faint">{label}</span>
    return (
        <UsagePopover
            label={label}
            title={usageTitle(agents.length, what)}
            agents={agents.map((a) => ({
                agentId: a.agent_id,
                name: a.name,
                href: a.can_open ? `/${encodeURIComponent(a.agent_id)}/connections/${page}` : undefined,
            }))}
        />
    )
}

type UsageSwitchProps = UsageProps & { label: string; busy: boolean; onChange: (on: boolean) => void }

/** The end of a row: how many agents use it, and whether they may. */
export function UsageSwitch({ label, busy, onChange, ...usage }: UsageSwitchProps) {
    return (
        <span className="flex items-center gap-14 type-ui">
            <Usage {...usage} />
            <Switch checked={usage.on} disabled={busy} aria-busy={busy || undefined} aria-label={label} onCheckedChange={onChange} />
        </span>
    )
}

type UsagePickProps = Omit<UsageProps, 'on'> & { value: Availability; busy: boolean; onChange: (value: Availability) => void }

/** The end of a row whose addon or server can be given to agents: how many have it, and which way. */
export function UsagePick({ value, busy, onChange, ...usage }: UsagePickProps) {
    return (
        <span className="flex items-center gap-14 type-ui">
            <span className="max-sm:hidden">
                <Usage {...usage} on={value !== 'off'} />
            </span>
            <ChoicePick label={`Availability of ${usage.what}`} value={value} options={AVAILABILITY} tone={availabilityTone(value)} busy={busy} onChange={onChange} />
        </span>
    )
}

type Asking = { question: Question; run: () => void; danger?: boolean }

/** A question to answer before something stops for agents; without one, it happens at once. */
export function useQuestion(): { ask: (question: Question | null, run: () => void, danger?: boolean) => void; dialog: ReactNode } {
    const [asking, setAsking] = useState<Asking | null>(null)
    return {
        ask: (question, run, danger) => (question ? setAsking({ question, run, danger }) : run()),
        dialog: (
            <Dialog
                open={asking !== null}
                tone={asking?.danger ? 'danger' : 'default'}
                title={asking?.question.title ?? ''}
                message={asking?.question.message}
                confirmLabel={asking?.question.confirm ?? 'Turn off'}
                onConfirm={() => {
                    setAsking(null)
                    asking?.run()
                }}
                onCancel={() => setAsking(null)}
            />
        ),
    }
}
