// The conversation list at the top of an app's chat (spec 071 frame K): this app's conversations
// with its current driver, the ones its schedules post into, and a new one.

import { Floating, Menu, MenuDivider, MenuItem, useDismiss } from '@vizier/design'
import { useEffect, useRef, useState, type RefObject } from 'react'
import { listConversations, type ConversationItem } from '../../api/endpoints/conversations'
import { appConversations, type AppConversation } from '../../lib/apps/conversations'
import { conversationTitle, sidebarTime } from '../../lib/conversations'

/** An agent's app conversations are few; this only bounds a runaway list. */
const MAX_PAGES = 10

type Props = {
    appId: string
    driver: { agent_id: string; name: string }
    current: string
    anchor: RefObject<HTMLElement | null>
    onSelect: (topic: string) => void
    onNew: () => void
    onClose: () => void
}

export function AppConversations({ appId, driver, current, anchor, onSelect, onNew, onClose }: Props) {
    const panel = useRef<HTMLDivElement>(null)
    const [items, setItems] = useState<ConversationItem[]>([])
    const [failed, setFailed] = useState(false)
    useDismiss(true, onClose, panel, anchor)

    useEffect(() => {
        let alive = true
        const read = async () => {
            const held: ConversationItem[] = []
            let cursor: string | undefined
            for (let page = 0; page < MAX_PAGES; page++) {
                const answer = await listConversations(driver.agent_id, { channel: 'app', cursor, limit: 100 })
                held.push(...answer.items)
                if (!answer.next) break
                cursor = answer.next
            }
            if (alive) setItems(held)
        }
        read().catch(() => alive && setFailed(true))
        return () => {
            alive = false
        }
    }, [driver.agent_id])

    useEffect(() => {
        const frame = requestAnimationFrame(() => panel.current?.querySelector<HTMLElement>('[role^="menuitem"]')?.focus())
        return () => cancelAnimationFrame(frame)
    }, [])

    const { own, scheduled } = appConversations(items, appId, current)
    const row = (c: AppConversation, scheduledRow: boolean) => (
        <MenuItem
            key={c.topic}
            role="menuitemradio"
            className="h-36!"
            icon={scheduledRow ? 'history' : undefined}
            selected={c.topic === current}
            label={scheduledRow ? c.title : conversationTitle(c.title, c.topic)}
            meta={c.at ? sidebarTime(c.at) : 'now'}
            onClick={() => {
                onClose()
                if (c.topic !== current) onSelect(c.topic)
            }}
        />
    )

    return (
        <Floating anchor={anchor} width={350} ref={panel} className="overflow-y-auto">
            <Menu
                aria-label={`Conversations with ${driver.name}`}
                className="w-full!"
                onKeyDown={(e) => {
                    if (e.key === 'Escape') anchor.current?.querySelector('button')?.focus()
                }}
            >
                <span className="px-8 py-6 type-small text-faint">Conversations with {driver.name}</span>
                {own.map((c) => row(c, false))}
                {scheduled.length > 0 && <span className="px-8 pt-10 pb-6 type-small text-faint">From schedules</span>}
                {scheduled.map((c) => row(c, true))}
                {failed && (
                    <span role="alert" className="px-8 py-6 type-small text-failed-text">
                        Couldn&apos;t load the other conversations
                    </span>
                )}
                <MenuDivider />
                <MenuItem
                    icon="plus"
                    label="New conversation"
                    onClick={() => {
                        onClose()
                        onNew()
                    }}
                />
                <span className="px-8 pt-8 pb-4 type-mono-xs text-faint">Earlier drivers&apos; conversations stay with those agents.</span>
            </Menu>
        </Floating>
    )
}
