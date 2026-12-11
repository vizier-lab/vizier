import { Dialog } from '@vizier/design'
import type { Kind } from '../../api/endpoints/integrations'

type Props = {
    /** The addon about to be added, when it has something to read first. */
    kind: Kind | null
    /** Who it is being added to. */
    agentName: string
    onAdd: (kind: Kind) => void
    onClose: () => void
}

/** What an addon lets the agent do, read before it is added. Nothing is added until the second button. */
export function AddonWarning({ kind, agentName, onAdd, onClose }: Props) {
    return (
        <Dialog
            open={kind !== null}
            title={`Add ${kind?.name ?? 'addon'} to ${agentName}?`}
            confirmLabel={`Add ${kind?.name ?? 'addon'}`}
            onConfirm={() => kind && onAdd(kind)}
            onCancel={onClose}
        >
            <div className="flex flex-col gap-10">
                {kind?.warning?.split('\n\n').map((paragraph) => (
                    <p key={paragraph} className="type-ui-para text-muted">
                        {paragraph}
                    </p>
                ))}
            </div>
        </Dialog>
    )
}
