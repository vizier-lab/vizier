import { Fold, ReviewedCall } from '@vizier/design'
import { useState } from 'react'
import type { ClientCallView } from '../../api/frames'
import { shownReviews } from '../../lib/projects'
import { projectHost } from '../../stores/projects'
import { toast } from '../../stores/toasts'
import { useWorkspace } from './workspace'

/** What was decided in the person's place during one stretch of work, where they read about that work. */
export function ReviewedCalls({ calls }: { calls: ClientCallView[] }) {
    const { scope, workspace } = useWorkspace()
    const [all, setAll] = useState(false)
    const [busy, setBusy] = useState<string | null>(null)
    const { shown, hidden } = shownReviews(workspace.reviews, calls.map((c) => c.callId), all ? Infinity : undefined)
    if (!shown.length) return null

    const allow = async (id: string) => {
        setBusy(id)
        try {
            await (await projectHost()).overrule(scope, id)
        } catch (e) {
            toast.error('That was not allowed', e instanceof Error ? e.message : undefined)
        } finally {
            setBusy(null)
        }
    }
    return (
        <ul aria-label="Reviewed for you" className="m-0 flex list-none flex-col p-0">
            {hidden > 0 && <Fold label={`${hidden} more reviewed`} onClick={() => setAll(true)} />}
            {shown.map((r) => (
                <li key={r.id}>
                    <ReviewedCall target={r.target} outcome={r.outcome} reason={r.reason} askedIn={r.asked_in} busy={busy === r.id} onAllow={() => void allow(r.id)} />
                </li>
            ))}
        </ul>
    )
}
