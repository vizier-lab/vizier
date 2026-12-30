import { Notice, PageCrown, TextLink } from '@vizier/design'
import { useCallback, useEffect, useState } from 'react'
import { useParams, useSearchParams } from 'react-router'
import { topicHistory } from '../api/endpoints/chat'
import { listConversations, type ConversationItem } from '../api/endpoints/conversations'
import { emptyTopic, reduce, type TopicState } from '../lib/frames'
import { ConversationHeader } from '../screens/chat/ConversationHeader'
import { MessageList } from '../screens/chat/MessageList'
import { useJump } from '../screens/chat/useJump'
import { useRecordRecent } from '../screens/search/useRecordRecent'
import { useAgents } from '../stores/agents'
import { assetSrc } from '../lib/fileUrls'
import { useHeight } from '../lib/useHeight'
import { useMobile } from '../lib/useMobile'
import { ConnectionBanner } from '../screens/shared/ConnectionBanner'
import { PageBackdrop } from '../screens/shared/PageBackdrop'
import { TopOverlay } from '../screens/shared/TopOverlay'

const PAGE = 50

/** "Discord conversation 123" until the picker has said more; a consultation by who asked. */
function labelOf(channel: string): { platform: 'Discord' | 'Telegram' | 'WhatsApp' | 'Consultation'; title: string } {
    const id = channel.split('__')[1] ?? channel
    if (channel.startsWith('consultation__')) return { platform: 'Consultation', title: `Asked by ${id}` }
    if (channel.startsWith('whatsapp__')) {
        return { platform: 'WhatsApp', title: id.endsWith('@g.us') ? 'WhatsApp group' : `WhatsApp chat ${id}` }
    }
    const platform = channel.startsWith('telegram__') ? 'Telegram' : 'Discord'
    return { platform, title: `${platform === 'Telegram' ? 'Telegram chat' : 'Discord channel'} ${id}` }
}

/**
 * A Discord or Telegram conversation, opened from the picker: its history, with no composer.
 * The agent answers there, on the platform; this page only lets you read it. A consultation
 * another agent sent opens here too, by its topic: only that agent writes in it.
 */
export default function ChatRead() {
    const { agentId = '' } = useParams()
    const [params] = useSearchParams()
    const channel = params.get('channel') ?? ''
    // A consultation is one topic of its channel; a platform conversation has none.
    const topic = params.get('topic') ?? 'DEFAULT'
    const agent = useAgents((s) => s.agents.find((a) => a.agent_id === agentId))
    const agentName = agent?.name ?? agentId
    const who = <span data-agent={agentId}>{agentName}</span>
    const { platform, title: fallbackTitle } = labelOf(channel)
    const [found, setFound] = useState<ConversationItem>()

    // The picker's list is where the server and channel names are resolved, so ask it.
    useEffect(() => {
        let live = true
        setFound(undefined)
        void (async () => {
            try {
                let cursor: string | undefined
                for (let page = 0; page < 20 && live; page++) {
                    const res = await listConversations(agentId, { channel: platform.toLowerCase() as 'discord' | 'telegram' | 'whatsapp' | 'consultation', cursor, limit: 100 })
                    const hit = res?.items.find((i) => i.channel === channel)
                    if (hit) return live && setFound(hit)
                    if (!res?.next) return
                    cursor = res.next
                }
            } catch {
                // keep the id-only label
            }
        })()
        return () => {
            live = false
        }
    }, [agentId, channel, platform])

    const id = channel.split('__')[1] ?? channel
    const named = found && found.title !== fallbackTitle
    const title = found?.title ?? fallbackTitle
    const consultation = platform === 'Consultation'
    const meta = (
        consultation
            ? ['consultation', found?.place, 'read-only']
            : [platform.toLowerCase(), named && found.place !== platform ? found.place : undefined, `${platform === 'Discord' ? 'channel' : 'chat'} ${id}`, 'read-only']
    )
        .filter(Boolean)
        .join(' · ')

    const [state, setState] = useState<TopicState>(() => emptyTopic())
    const [exhausted, setExhausted] = useState(false)
    const [loading, setLoading] = useState(true)
    const [loadingOlder, setLoadingOlder] = useState(false)
    const [error, setError] = useState<string>()
    const { jump, onJumped } = useJump()

    useEffect(() => {
        let live = true
        setState(emptyTopic())
        setExhausted(false)
        setError(undefined)
        setLoading(true)
        topicHistory(agentId, topic, { channel, limit: PAGE }).then(
            (entries) => {
                if (!live) return
                setState((s) => reduce(s, { type: 'history', entries: entries ?? [] }))
                setExhausted((entries?.length ?? 0) < PAGE)
                setLoading(false)
            },
            (e) => live && setError(e instanceof Error ? e.message : 'The conversation could not be loaded.')
        )
        return () => {
            live = false
        }
    }, [agentId, channel, topic])

    const loadOlder = useCallback(async () => {
        const oldest = state.entries[0]
        if (!oldest || loadingOlder) return
        setLoadingOlder(true)
        try {
            const older = await topicHistory(agentId, topic, { channel, limit: PAGE, before: oldest.timestamp })
            setState((s) => reduce(s, { type: 'history', entries: older ?? [], position: 'older' }))
            setExhausted((older?.length ?? 0) < PAGE)
        } finally {
            setLoadingOlder(false)
        }
    }, [agentId, channel, topic, state.entries, loadingOlder])

    const [topBox, topHeight] = useHeight(140)
    const [barBox, barHeight] = useHeight(56)
    const [scrolled, setScrolled] = useState(false)
    const mobile = useMobile()
    const query = new URLSearchParams(consultation ? { channel, topic } : { channel })
    useRecordRecent(state.entries.length ? { href: `/${agentId}/chat/read?${query}`, title, kind: 'chat', agentId } : null)

    return (
        <PageBackdrop page="chat" narrow={mobile}>
            <div className="relative isolate flex min-h-0 flex-1 flex-col">
                {!mobile && <PageCrown agentId={agentId} />}
                <TopOverlay
                    ref={topBox}
                    scrolled={scrolled}
                    barRef={barBox}
                    solid={mobile}
                    below={
                        <>
                            <ConnectionBanner />
                            <div className="px-16 py-8 sm:px-24">
                                <Notice tone="info">
                                    {consultation
                                        ? <>Another agent consulted {who} here. You can read it; only that agent writes in it.</>
                                        : <>This conversation happens on {platform}. You can read it here; to reply, talk to {who} there.</>}{' '}
                                    <TextLink href={`/${agentId}/connections/channels/${platform.toLowerCase()}?tab=conversations`}>
                                        {consultation ? 'All consultations' : `All ${platform} conversations`}
                                    </TextLink>
                                </Notice>
                            </div>
                        </>
                    }
                >
                    <ConversationHeader agentId={agentId} title={title} meta={meta} current={{ channel }} />
                </TopOverlay>
                {error ? (
                    <div className="p-24" style={{ paddingTop: topHeight + 24 }}>
                        <Notice tone="failed" title="Couldn’t load this conversation">{error}</Notice>
                    </div>
                ) : (
                    <MessageList
                        topInset={topHeight}
                        onScrolled={setScrolled}
                        meltAt={mobile ? undefined : barHeight}
                        state={state}
                        loading={loading}
                        agent={{ id: agentId, name: agentName, image: assetSrc(agent?.avatar_url) }}
                        hasOlder={!exhausted}
                        loadingOlder={loadingOlder}
                        onLoadOlder={() => void loadOlder()}
                        jump={state.entries.length ? jump : undefined}
                        onJumped={onJumped}
                        onReact={() => {}}
                        byPlatformName
                    />
                )}
            </div>
        </PageBackdrop>
    )
}
