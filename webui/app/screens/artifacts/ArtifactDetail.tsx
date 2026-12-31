import { KeyValueList, Skeleton } from '@vizier/design'
import { useEffect, useState, type ReactNode } from 'react'
import { CHANNEL } from '../../api/endpoints/chat'
import { getArtifact, type ArtifactDetail as Detail, type ArtifactItem } from '../../api/endpoints/artifacts'
import { actionLabel, bytesLabel, kindName, referenceLabel } from '../../lib/artifacts'
import { absoluteTime, relativeTime } from '../../lib/format'
import { DeleteButton } from '../shared/Entries'

/** The preview's panel for an artifact: where it is from, where it is used and who changed it. */
export function ArtifactDetail({ artifact, onDelete }: { artifact: ArtifactItem; onDelete?: () => void }) {
    const [detail, setDetail] = useState<Detail>()
    const [error, setError] = useState<string>()

    useEffect(() => {
        let alive = true
        getArtifact(artifact.agent_id, artifact.id).then(
            (d) => alive && setDetail(d),
            (e) => alive && setError(e instanceof Error && e.message ? e.message : 'The rest couldn’t be loaded.')
        )
        return () => {
            alive = false
        }
    }, [artifact.agent_id, artifact.id])

    const origin = detail?.origin
    return (
        <div className="flex flex-col gap-24">
            <KeyValueList
                items={[
                    ...(origin?.channel
                        ? [{
                              label: 'From',
                              // Only the app's own conversations have a page here.
                              value: origin.channel === CHANNEL && origin.topic ? <a className="underline underline-offset-2 hover:text-fg" href={`/${artifact.agent_id}/chat/${origin.topic}`}>A conversation</a> : origin.channel,
                          }]
                        : []),
                    { label: 'Type', value: kindName(artifact.kind) },
                    { label: 'Size', value: bytesLabel(artifact.size) },
                    { label: 'Changed', value: <time dateTime={artifact.updated_at} title={absoluteTime(artifact.updated_at)}>{relativeTime(artifact.updated_at)}</time> },
                    { label: 'Version', value: artifact.version },
                ]}
            />
            {error ? (
                <p role="alert" className="type-small text-failed-text">{error}</p>
            ) : !detail ? (
                <Skeleton variant="lines" lines={3} />
            ) : (
                <>
                    <Part title="Used in">
                        {detail.references.length === 0 ? (
                            <p className="type-small text-faint">Nothing uses it yet.</p>
                        ) : (
                            detail.references.map((r) => (
                                <p key={`${r.kind}-${r.label}-${r.created_at}`} className="type-small text-muted [overflow-wrap:anywhere]">
                                    {r.href ? <a className="underline underline-offset-2 hover:text-fg" href={r.href}>{referenceLabel(r)}</a> : referenceLabel(r)}
                                </p>
                            ))
                        )}
                    </Part>
                    <Part title="History">
                        {detail.events.length === 0 && <p className="type-small text-faint">No changes recorded.</p>}
                        {detail.events.map((e) => (
                            <p key={e.id} className="type-small text-muted">
                                {actionLabel(e)} by {e.actor_name}, <time dateTime={e.created_at} title={absoluteTime(e.created_at)}>{relativeTime(e.created_at)}</time>
                            </p>
                        ))}
                    </Part>
                </>
            )}
            {onDelete && <DeleteButton className="self-start" onClick={onDelete}>Delete this file</DeleteButton>}
        </div>
    )
}

function Part({ title, children }: { title: string; children: ReactNode }) {
    return (
        <section aria-label={title} className="flex flex-col gap-6">
            <h3 className="type-ui-strong text-fg">{title}</h3>
            {children}
        </section>
    )
}
