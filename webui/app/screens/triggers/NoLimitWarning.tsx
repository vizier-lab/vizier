import { Notice } from '@vizier/design'

/** Without a run limit nothing bounds what reaches people (FR-016). */
export function NoLimitWarning({ limit }: { limit: number | null }) {
    if (limit !== null) return null
    return (
        <Notice tone="retrying" icon="alert" title="No run limit">
            Every important event can start a run and send you its result.
        </Notice>
    )
}
