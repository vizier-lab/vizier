import { newTopicId } from '../../lib/newTopic'
import { SessionList } from '@vizier/design'
import { useEffect, useMemo, useState } from 'react'
import { useLocation, useNavigate, useSearchParams } from 'react-router'
import { renameTopic } from '../../api/endpoints/chat'
import { pinConversation, type ConversationItem } from '../../api/endpoints/conversations'
import { toast } from '../../stores/toasts'
import { DeleteConversation, type DeleteTarget } from '../chat/DeleteConversation'
import { conversationHref, conversationTitle, sidebarSections, sidebarTime } from '../../lib/conversations'
import { unreadAt } from '../../lib/notifications'
import { useNotifications } from '../../stores/notifications'
import { topicKey } from '../../stores/connection'
import { useConversationList } from '../../stores/conversationList'
import { useRemote } from '../../stores/remote'
import { useTurns } from '../../stores/turns'
import { SESSIONS_STEP, useSessions } from './useSessions'

/**
 * An agent's conversations, grouped by day, with search, paging, rename and delete:
 * the lower half of the desktop agent column, and the whole of the phone's topic sheet.
 */
export function AgentConversations({ agentId }: { agentId: string }) {
    const navigate = useNavigate()
    const { pathname } = useLocation()
    const [search] = useSearchParams()
    const [shown, setShown] = useState(SESSIONS_STEP)
    const [sessionQuery, setSessionQuery] = useState('')
    // The conversation being deleted, while its confirmation is open; and a count that makes the list look again.
    const [deleting, setDeleting] = useState<DeleteTarget | null>(null)
    const listVersion = useConversationList((s) => s.version)
    const listChanged = useConversationList((s) => s.changed)
    // The server searches; it is asked once typing pauses.
    const [sessionSearch, setSessionSearch] = useState('')
    useEffect(() => {
        const id = setTimeout(() => setSessionSearch(sessionQuery.trim()), 250)
        return () => clearTimeout(id)
    }, [sessionQuery])

    const turns = useTurns((s) => s.topics)
    const hosted = useRemote((s) => s.hosted)
    // A conversation made out of turn (an agent's `webui_create_conversation`) reaches this view as
    // a `resync`; that is the cue to look at the list now instead of on the next slow poll.
    const staleTick = useNotifications((s) => s.staleTick)

    const { items, pinned, total } = useSessions(agentId, `${pathname}#${listVersion}#${staleTick}`, shown, sessionSearch)

    const isLive = (topic: string) => (turns[topicKey(agentId, topic)]?.phase ?? 'idle') !== 'idle'
    const chats = useNotifications((s) => s.chats)

    // The conversation on screen: a WebUI topic by id, a Discord or Telegram one by channel.
    const topicId = pathname.match(/^\/[^/]+\/chat\/([^/]+)$/)?.[1]
    const channel = pathname.endsWith('/chat/read') ? search.get('channel') : null
    const isCurrent = (c: (typeof items)[number]) =>
        channel ? c.channel === channel : c.kind === 'webui' && !!topicId && c.latest_topic === decodeURIComponent(topicId)

    const groups = useMemo(() => {
        const shownPinned = new Set(pinned.map((c) => `${c.channel}#${c.latest_topic}`))
        const sections: { label: string; icon?: 'pin'; items: ConversationItem[] }[] = [
            { label: 'Pinned', icon: 'pin' as const, items: pinned },
            // A pinned one is listed once, under Pinned. A search lists none there, so it shows them among the rest.
            ...sidebarSections(items.filter((c) => !shownPinned.has(`${c.channel}#${c.latest_topic}`))),
        ].filter((g) => g.items.length)
        return sections.map((g) => ({
                label: g.label,
                icon: g.icon,
                items: g.items.map((c) => ({
                    key: `${c.channel}#${c.latest_topic}`,
                    // A consultation another agent sent: "⇄ Asked by Support".
                    title: c.kind === 'consultation' ? `⇄  ${c.title}` : conversationTitle(c.title, c.latest_topic),
                    time: sidebarTime(c.last_activity),
                    live: c.kind === 'webui' && isLive(c.latest_topic),
                    remote: c.kind === 'webui' && !!hosted[topicKey(agentId, c.latest_topic)],
                    unread: unreadAt(chats, conversationHref(agentId, c)),
                    href: conversationHref(agentId, c),
                    active: isCurrent(c),
                    // Only the WebUI's own conversations: Discord and Telegram ones belong to those platforms.
                    deletable: c.kind === 'webui',
                    renamable: c.kind === 'webui',
                    pinned: !!c.pinned,
                })),
            }))
    }, [items, pinned, turns, hosted, chats, topicId, channel, agentId])

    const newConversation = () => navigate(`/${agentId}/chat/${newTopicId()}`)

    useEffect(() => setShown(SESSIONS_STEP), [agentId, sessionSearch])
    useEffect(() => setSessionQuery(''), [agentId])

    return (
        <>
            <SessionList
                groups={groups}
                onNew={newConversation}
                onDelete={(key) => {
                    const c = [...pinned, ...items].find((i) => `${i.channel}#${i.latest_topic}` === key)
                    if (c) setDeleting({ topic: c.latest_topic, title: conversationTitle(c.title, c.latest_topic) })
                }}
                onPin={async (key, pin) => {
                    const c = [...pinned, ...items].find((i) => `${i.channel}#${i.latest_topic}` === key)
                    if (!c) return
                    try {
                        await pinConversation(agentId, c, pin)
                        listChanged()
                    } catch (e) {
                        toast.error(pin ? "Couldn't pin the conversation" : "Couldn't unpin the conversation", e instanceof Error ? e.message : undefined)
                    }
                }}
                onRename={async (key, title) => {
                    const c = [...pinned, ...items].find((i) => `${i.channel}#${i.latest_topic}` === key)
                    if (!c) return
                    try {
                        await renameTopic(agentId, c.latest_topic, title)
                        listChanged()
                    } catch (e) {
                        toast.error("Couldn't rename the conversation", e instanceof Error ? e.message : undefined)
                    }
                }}
                search={{ value: sessionQuery, onChange: setSessionQuery }}
                empty={sessionSearch ? 'No conversation matched.' : undefined}
                showAll={
                    total > items.length
                        ? { label: 'Show more', onSelect: () => setShown((n) => n + SESSIONS_STEP) }
                        : undefined
                }
            />
            <DeleteConversation
                agentId={agentId}
                target={deleting}
                onClose={() => setDeleting(null)}
                onDeleted={(topic) => {
                    listChanged()
                    if (topicId && decodeURIComponent(topicId) === topic) navigate(`/${agentId}/chat/${newTopicId()}`)
                }}
            />
        </>
    )
}
