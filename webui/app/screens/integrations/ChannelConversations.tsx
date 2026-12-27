import { EntryList, EntryRow, LoadMore, MenuItem, MoreMenu, Select, Skeleton } from '@vizier/design'
import { useCallback, useEffect, useRef, useState } from 'react'
import { listConversations, pinConversation, type ConversationItem, type ConversationKind, type ConversationPage } from '../../api/endpoints/conversations'
import { conversationHref, sidebarTime } from '../../lib/conversations'
import { count } from '../../lib/format'
import { toast } from '../../stores/toasts'
import { FindBar, NothingMatched, PageEmpty, needsSearch, useGo } from '../shared/Entries'

const SEARCH_MS = 250
const EVERY = ''

const SEARCH_LABEL: Partial<Record<ConversationKind, string>> = {
    discord: 'Search channels, servers and messages',
    telegram: 'Search chats and messages',
}

const keyOf = (c: ConversationItem) => `${c.channel}#${c.latest_topic}`

/** What was said to the agent on one channel, newest first: the server searches it and hands it over a page at a time. */
export function ChannelConversations({ agentId, kind }: { agentId: string; kind: ConversationKind }) {
    const [query, setQuery] = useState('')
    const [q, setQ] = useState('')
    const [place, setPlace] = useState(EVERY)
    const [pinned, setPinned] = useState<ConversationItem[]>([])
    const [page, setPage] = useState<ConversationPage>()
    // How many there are with nothing narrowing them: whether the list is long enough to search.
    const [all, setAll] = useState(0)
    const [loading, setLoading] = useState(false)
    const [failed, setFailed] = useState(false)
    const asked = useRef(0)
    const narrowed = !!q || !!place

    useEffect(() => {
        const id = setTimeout(() => setQ(query.trim()), SEARCH_MS)
        return () => clearTimeout(id)
    }, [query])

    const load = useCallback(async () => {
        const mine = ++asked.current
        setLoading(true)
        try {
            const [first, top] = await Promise.all([
                listConversations(agentId, { channel: kind, q, place }),
                q || place ? undefined : listConversations(agentId, { channel: kind, pinned: true, limit: 100 }),
            ])
            if (mine !== asked.current) return
            setPage(first)
            setPinned(top?.items ?? [])
            if (!q && !place) setAll(first.total)
            setFailed(false)
        } catch {
            if (mine === asked.current) setFailed(true)
        } finally {
            if (mine === asked.current) setLoading(false)
        }
    }, [agentId, kind, q, place])
    useEffect(() => {
        void load()
        return () => void asked.current++
    }, [load])

    const more = async () => {
        if (!page?.next) return
        const mine = ++asked.current
        setLoading(true)
        try {
            const next = await listConversations(agentId, { channel: kind, q, place, cursor: page.next })
            if (mine === asked.current) setPage({ ...next, items: [...page.items, ...next.items] })
        } catch (e) {
            if (mine === asked.current) toast.error('Couldn’t load more conversations', e instanceof Error ? e.message : undefined)
        } finally {
            if (mine === asked.current) setLoading(false)
        }
    }

    const pin = async (c: ConversationItem) => {
        try {
            await pinConversation(agentId, c, !c.pinned)
            await load()
        } catch (e) {
            toast.error(c.pinned ? 'Couldn’t unpin the conversation' : 'Couldn’t pin the conversation', e instanceof Error ? e.message : undefined)
        }
    }

    if (failed && !page) return <PageEmpty kind="error" title="Couldn’t load conversations" message="Open the page again to retry." />
    if (!page) return <Skeleton variant="rows" lines={5} />
    if (!all && !narrowed) return <PageEmpty kind="empty" icon="chat" title="No conversations yet" message="They show here once someone writes to the agent." />

    const top = new Set(pinned.map(keyOf))
    const rest = page.items.filter((c) => !top.has(keyOf(c)))
    const places = page.places ?? []
    const row = (c: ConversationItem) => <ConversationEntry key={keyOf(c)} agentId={agentId} conversation={c} onPin={() => void pin(c)} />
    return (
        <>
            {(needsSearch(all) || narrowed || !!query) && (
                <FindBar label={SEARCH_LABEL[kind] ?? 'Search messages'} value={query} onValueChange={setQuery} count={narrowed ? `${count(page.total)} of ${count(all)}` : count(all)}>
                    {(places.length > 1 || !!place) && (
                        <Select
                            aria-label="Server"
                            className="w-200 max-sm:w-full"
                            value={place}
                            onChange={setPlace}
                            options={[{ value: EVERY, label: 'All servers' }, ...places.map((p) => ({ value: p.name, label: `${p.name} (${count(p.count)})` }))]}
                        />
                    )}
                </FindBar>
            )}
            {failed && <p role="alert" className="pb-12 type-ui text-failed-text">Couldn’t search the conversations. Try again.</p>}
            {page.items.length === 0 ? (
                <NothingMatched />
            ) : (
                <>
                    {pinned.length > 0 && (
                        <>
                            <p className="pb-4 type-label uppercase text-faint">Pinned</p>
                            <EntryList aria-label="Pinned" className="mt-0 mb-16">{pinned.map(row)}</EntryList>
                            {rest.length > 0 && <p className="pb-4 type-label uppercase text-faint">Recent</p>}
                        </>
                    )}
                    <EntryList aria-label="Conversations" className="mt-0">{rest.map(row)}</EntryList>
                    {page.next && <LoadMore label="Show more" remaining={page.total - page.items.length} loading={loading} onLoad={() => void more()} className="justify-start!" />}
                </>
            )}
        </>
    )
}

function ConversationEntry({ agentId, conversation: c, onPin }: { agentId: string; conversation: ConversationItem; onPin: () => void }) {
    const go = useGo()
    return (
        <EntryRow
            name={c.title}
            detail={c.place}
            fact={sidebarTime(c.last_activity)}
            {...go(conversationHref(agentId, c))}
            action={
                <MoreMenu label={`More for ${c.title}`}>
                    <MenuItem icon="pin" label={c.pinned ? 'Unpin' : 'Pin to the top'} onClick={onPin} />
                </MoreMenu>
            }
        />
    )
}
