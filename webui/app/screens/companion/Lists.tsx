import { ConversationRow, IslandList, Picker } from '@vizier/design'
import { useEffect, useMemo, useRef, useState } from 'react'
import { listConversations, type ConversationItem } from '../../api/endpoints/conversations'
import { conversationTitle, rowTime, sections } from '../../lib/conversations'
import { count } from '../../lib/format'
import type { ChatChoice } from '../../lib/modelOverride'
import { modelList, type ModelChoices } from '../chat/modelChoices'

const SEARCH_MS = 250

/** The agent's chats, newest first. Those on Discord and the like can only be read, so they are not here. */
export function Conversations({ agentId, agentName, topicId, onSelect }: { agentId: string; agentName: string; topicId: string; onSelect: (topicId: string) => void }) {
    const [query, setQuery] = useState('')
    const [items, setItems] = useState<ConversationItem[]>([])
    const [total, setTotal] = useState<number>()
    const [next, setNext] = useState<string | null>(null)
    const [loading, setLoading] = useState(true)
    const [failed, setFailed] = useState(false)
    const newest = useRef(0)

    const read = async (cursor?: string) => {
        const mine = ++newest.current
        setLoading(true)
        try {
            const page = await listConversations(agentId, { q: query.trim(), channel: 'webui', cursor })
            if (mine !== newest.current) return
            setItems((before) => (cursor ? [...before, ...page.items] : page.items))
            setTotal(page.total)
            setNext(page.next ?? null)
            setFailed(false)
        } catch {
            if (mine === newest.current) setFailed(true)
        } finally {
            if (mine === newest.current) setLoading(false)
        }
    }
    useEffect(() => {
        const timer = setTimeout(() => void read(), query ? SEARCH_MS : 0)
        return () => {
            clearTimeout(timer)
            newest.current++
        }
    }, [agentId, query]) // eslint-disable-line react-hooks/exhaustive-deps

    const groups = useMemo(() => sections(items), [items])
    return (
        <IslandList>
            <Picker<ConversationItem>
                fill
                label="Conversations"
                itemHeight={52}
                search={{
                    placeholder: `Search conversations with ${agentName}`,
                    value: query,
                    onChange: setQuery,
                    total: total === undefined ? undefined : count(total),
                    mode: 'server',
                    autoFocus: true,
                }}
                sections={groups}
                getKey={(c) => c.latest_topic}
                loading={loading}
                onEndReached={next && !failed ? () => void read(next) : undefined}
                onSelect={(c) => onSelect(c.latest_topic)}
                renderItem={(c, { query: q }) => (
                    <ConversationRow
                        kind={c.kind}
                        title={conversationTitle(c.title, c.latest_topic)}
                        query={q}
                        place={c.place}
                        time={rowTime(c.last_activity)}
                        selected={c.latest_topic === topicId}
                    />
                )}
                empty={failed ? 'The conversations could not be loaded. Go back and try again.' : query.trim() ? 'No conversation matched. Try another word.' : 'No conversations yet.'}
                remainder={failed && items.length > 0 ? 'More conversations could not be loaded.' : undefined}
            />
        </IslandList>
    )
}

/** The models this chat can use instead of the agent's own, and how hard the one in use thinks. */
export function Models({ models, agentName, onChange }: { models: ModelChoices; agentName: string; onChange: (choice: ChatChoice | null) => void }) {
    const list = modelList(models, onChange)
    return (
        <IslandList>
            <Picker {...list} fill search={{ ...list.search, autoFocus: true }} remainder={`Only for this chat. ${agentName}’s own model stays as it is.`} />
        </IslandList>
    )
}
