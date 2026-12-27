import { EntryRow, FilterTabs, MenuDivider, MenuItem, MoreMenu, Skeleton } from '@vizier/design'
import { useCallback, useEffect, useState } from 'react'
import { getShare, listShares, revokeShare, sharePath, type ShareListItem } from '../../api/shares'
import { transport } from '../../api/transport'
import { longDate } from '../../lib/format'
import { exportOfflineSnapshot } from '../../lib/share/export'
import { parseSnapshot } from '../../lib/share/schema'
import { ConfirmDialog } from '../shared/ConfirmDialog'
import { FindBar, FoldedGroup, Group, NothingMatched, PageEmpty, PagedGroup, Section, Sections, hit, needsSearch, useListView } from '../shared/Entries'
import { PageFrame } from '../shared/PageFrame'
import { useSession } from '../../stores/session'
import { toast } from '../../stores/toasts'

/** Who can open it: "anyone with the link", "anyone signed in", "3 people". */
export function formatAudience(item: ShareListItem): string {
    switch (item.audience) {
        case 'public':
            return 'anyone with the link'
        case 'signed_in':
            return 'anyone signed in'
        case 'specific':
            return `${item.people_count} ${item.people_count === 1 ? 'person' : 'people'}`
    }
}

export const HIDDEN_TITLE = 'Title not shown'

/**
 * What can be done with a share. Without a title the viewer is not in the audience and could not
 * open it. Downloading the file is the author's alone, so only among one's own (`all` is everyone's).
 */
export function shareActions(item: ShareListItem, all: boolean) {
    const live = !item.revoked_at
    const open = live && item.title !== undefined
    return { open, copy: open, download: open && !all, revoke: live }
}

type RowProps = {
    item: ShareListItem
    all: boolean
    onCopy: (shareId: string) => void
    onDownload: (item: ShareListItem) => void
    onRevoke: (item: ShareListItem) => void
}

/** One share. The row opens the shared page in a tab of its own. */
export function ShareRow({ item, all, onCopy, onDownload, onRevoke }: RowProps) {
    const can = shareActions(item, all)
    const title = item.title ?? HIDDEN_TITLE
    const href = sharePath(item.share_id)
    return (
        <EntryRow
            name={title}
            detail={[item.agent_name, all && `by ${item.creator_name ?? 'someone'}`, formatAudience(item)].filter(Boolean).join(' · ')}
            fact={longDate(item.created_at)}
            off={!can.open}
            {...(can.open && { href, onSelect: () => window.open(href, '_blank', 'noopener,noreferrer') })}
            action={
                can.revoke && (
                    <MoreMenu label={`More for ${title}`} size="sm">
                        {can.copy && <MenuItem label="Copy link" onClick={() => onCopy(item.share_id)} />}
                        {can.download && <MenuItem label="Download file" onClick={() => onDownload(item)} />}
                        {can.copy && <MenuDivider />}
                        <MenuItem label="Revoke" tone="danger" onClick={() => onRevoke(item)} />
                    </MoreMenu>
                )
            }
        />
    )
}

export function MySharesPage() {
    const can = useSession((s) => s.can)
    const isAdmin = can('agents:manage_all') && can('agents:share_conversations')
    const view = useListView()
    const [all, setAll] = useState(false)
    const [shares, setShares] = useState<ShareListItem[]>([])
    const [loading, setLoading] = useState(true)
    const [error, setError] = useState<string>()
    const [revoking, setRevoking] = useState<ShareListItem | null>(null)
    const [revokingBusy, setRevokingBusy] = useState(false)

    const load = useCallback(async (showAll: boolean) => {
        setLoading(true)
        setError(undefined)
        try {
            const data = await listShares({ all: showAll })
            setShares(data)
        } catch (e) {
            setError(e instanceof Error ? e.message : 'Failed to load shares')
        } finally {
            setLoading(false)
        }
    }, [])

    useEffect(() => {
        load(all)
    }, [all, load])

    // The author's own copy of the snapshot as a file: read through the same route a visitor uses.
    const handleDownload = async (item: ShareListItem) => {
        try {
            const data = await getShare(item.share_id)
            const parsed = parseSnapshot(data.snapshot)
            if (!parsed.ok) throw new Error('The saved snapshot could not be read.')
            const { filename } = await exportOfflineSnapshot(parsed.snapshot)
            toast.success(`Exported ${filename}`)
        } catch (e) {
            toast.error('Could not download the file', e instanceof Error ? e.message : undefined)
        }
    }

    const handleCopy = (shareId: string) => {
        const url = `${transport.origin}/share/${shareId}`
        navigator.clipboard.writeText(url)
        toast.success('Link copied to clipboard')
    }

    const handleRevokeConfirm = async () => {
        if (!revoking) return
        setRevokingBusy(true)
        try {
            await revokeShare(revoking.share_id)
            toast.success('Share revoked')
            setRevoking(null)
            await load(all)
        } catch (e) {
            toast.error('Failed to revoke share', e instanceof Error ? e.message : undefined)
        } finally {
            setRevokingBusy(false)
        }
    }

    const found = shares.filter((s) => hit(view.q, s.title, s.agent_name, all ? s.creator_name : undefined))
    const open = found.filter((s) => !s.revoked_at)
    const revoked = found.filter((s) => s.revoked_at)
    const row = (item: ShareListItem) => (
        <ShareRow key={item.share_id} item={item} all={all} onCopy={handleCopy} onDownload={(s) => void handleDownload(s)} onRevoke={setRevoking} />
    )

    return (
        <PageFrame
            title="Shared conversations"
            width="column"
            actions={
                isAdmin && (
                    <FilterTabs
                        aria-label="Whose conversations"
                        value={all ? 'all' : 'mine'}
                        onChange={(v) => setAll(v === 'all')}
                        options={[
                            { value: 'mine', label: 'Mine' },
                            { value: 'all', label: 'All' },
                        ]}
                    />
                )
            }
        >
            {error ? (
                <PageEmpty kind="error" title="Couldn’t load the shared conversations" message={error} />
            ) : loading ? (
                <Skeleton variant="sections" />
            ) : shares.length === 0 ? (
                <PageEmpty
                    icon="link"
                    title="No shared conversations"
                    message={all ? 'Nobody here has shared a conversation yet.' : 'Use the Share button in a chat to make a link.'}
                />
            ) : (
                <>
                    {(view.q || needsSearch(shares.length)) && <FindBar label="Search shared conversations" value={view.q} onValueChange={view.setQ} />}
                    {found.length === 0 ? (
                        <NothingMatched />
                    ) : (
                        <Sections>
                            <Section title="Shared" description="Revoking a link stops visitors at once.">
                                {open.length > 0 ? (
                                    // Level with the section's name, like any other list in one.
                                    <div className="-mt-10">
                                        <PagedGroup label="Shared" items={open} render={row} page={view.page} onPage={view.setPage} />
                                    </div>
                                ) : (
                                    <p className="type-small text-faint">Nothing is shared now.</p>
                                )}
                            </Section>
                            {revoked.length > 0 && (
                                <Section title="Revoked">
                                    <FoldedGroup summary={`${revoked.length} ${revoked.length === 1 ? 'conversation' : 'conversations'}`}>
                                        <Group label="Revoked" items={revoked} render={row} />
                                    </FoldedGroup>
                                </Section>
                            )}
                        </Sections>
                    )}
                </>
            )}

            <ConfirmDialog
                open={revoking !== null}
                title={revoking?.title ? `Revoke “${revoking.title}”?` : 'Revoke this share?'}
                message="Anyone with the link will no longer be able to open it. This cannot be undone."
                confirmLabel={revokingBusy ? 'Revoking…' : 'Revoke link'}
                onConfirm={handleRevokeConfirm}
                onCancel={() => setRevoking(null)}
            />
        </PageFrame>
    )
}
