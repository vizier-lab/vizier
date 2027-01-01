import {
    ConversationRow,
    Picker,
    PickerAction,
    type PickerProps,
} from '@vizier/design'
import {
    useCallback,
    useEffect,
    useMemo,
    useRef,
    useState,
    type ReactElement,
} from 'react'
import {
    listConversations,
    type ConversationItem,
} from '../../api/endpoints/conversations'
import { count } from '../../lib/format'
import { conversationTitle, isCurrentConversation, rowTime, sections } from '../../lib/conversations'

type Props = {
    agentId: string
    /** The button that opens the picker (the TopicHeader). */
    /** Absent: the list shows inline, always open (the phone layout). */
    trigger?: PickerProps<ConversationItem>['trigger'] & ReactElement
    width?: number
    open: boolean
    onOpenChange: (open: boolean) => void
    onSelect: (conversation: ConversationItem) => void
    onNew: () => void
    /** Offers a project beside a new conversation. */
    onOpenProject?: () => void
    /** The conversation open now: `channel` and, for the WebUI, its topic. */
    current?: { topic?: string; channel?: string }
    /** Topics with a turn running, to show a live dot. */
    liveTopics?: string[]
}

const SEARCH_MS = 250

/**
 * The person's WebUI conversations with an agent, newest first; those on chat platforms are under
 * Connections. Each search fetches a page from the server and scrolling to the end the next, so a
 * thousand conversations cost one page at a time.
 */
export function ConversationPicker({
    agentId,
    trigger,
    width = 400,
    open,
    onOpenChange,
    onSelect,
    onNew,
    onOpenProject,
    current,
    liveTopics = [],
}: Props) {
    const [query, setQuery] = useState('')
    const [items, setItems] = useState<ConversationItem[]>([])
    const [total, setTotal] = useState<number>()
    const [next, setNext] = useState<string | null>(null)
    // Loading from the start: the first fetch waits a tick after opening, and an empty list
    // shown before it would read as "no conversations".
    const [loading, setLoading] = useState(true)
    const [failed, setFailed] = useState(false)
    const generation = useRef(0)

    const fetchPage = useCallback(
        async (cursor?: string) => {
            const mine = ++generation.current
            setLoading(true)
            try {
                const page = await listConversations(agentId, {
                    q: query.trim(),
                    channel: 'webui',
                    cursor,
                })
                if (mine !== generation.current) return
                setItems((prev) =>
                    cursor ? [...prev, ...page.items] : page.items
                )
                setTotal(page.total)
                setNext(page.next ?? null)
                setFailed(false)
            } catch {
                if (mine === generation.current) setFailed(true)
            } finally {
                if (mine === generation.current) setLoading(false)
            }
        },
        [agentId, query]
    )

    // A new search starts over, after a pause for typing; opening it looks again.
    useEffect(() => {
        if (!open) return
        const id = setTimeout(() => void fetchPage(), query ? SEARCH_MS : 0)
        return () => clearTimeout(id)
    }, [open, fetchPage]) // eslint-disable-line react-hooks/exhaustive-deps

    const groups = useMemo(() => sections(items), [items])
    const remaining = Math.max(0, (total ?? 0) - items.length)
    const key = (c: ConversationItem) => `${c.channel}#${c.latest_topic}`
    const isCurrent = (c: ConversationItem) =>
        !!current && isCurrentConversation(c, current)

    return (
        <Picker<ConversationItem>
            label="Conversations"
            width={width}
            itemHeight={52}
            open={open}
            onOpenChange={onOpenChange}
            trigger={trigger}
            search={{
                placeholder: 'Search conversations',
                total: total === undefined ? undefined : count(total),
                value: query,
                onChange: setQuery,
                mode: 'server',
            }}
            sections={groups}
            getKey={key}
            loading={loading}
            onEndReached={next ? () => void fetchPage(next) : undefined}
            renderItem={(c, { query: q }) => (
                <ConversationRow
                    kind={c.kind}
                    title={conversationTitle(c.title, c.latest_topic)}
                    query={q}
                    place={c.place}
                    live={
                        liveTopics.includes(c.latest_topic)
                    }
                    time={rowTime(c.last_activity)}
                    selected={isCurrent(c)}
                />
            )}
            onSelect={onSelect}
            empty={
                failed ? (
                    <>
                        <span className="type-body-strong text-fg">Couldn’t load conversations</span>
                        <span>Close and reopen to try again.</span>
                    </>
                ) : query.trim() ? (
                    <>
                        <span className="type-body-strong text-fg">No conversation matched</span>
                        <span>Try another search.</span>
                    </>
                ) : (
                    <>
                        <span className="type-body-strong text-fg">No conversations yet</span>
                        <span>Start one below.</span>
                    </>
                )
            }
            remainder={
                failed && items.length > 0
                    ? 'Couldn’t load more conversations'
                    : remaining > 0
                      ? `${count(remaining)} more · scroll to load`
                      : undefined
            }
            footer={
                <div className="flex w-full items-center justify-between gap-12">
                    <PickerAction icon="plus" onClick={onNew}>
                        New conversation
                    </PickerAction>
                    {onOpenProject && <PickerAction onClick={onOpenProject}>Open a project</PickerAction>}
                </div>
            }
        />
    )
}
