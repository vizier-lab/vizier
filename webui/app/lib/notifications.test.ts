import { describe, expect, it } from 'vitest'
import {
    applyAllRead,
    applyRead,
    belongs,
    entryLabel,
    isViewing,
    mergePage,
    notificationHref,
    samePath,
    unreadByAgent,
    unreadByApp,
} from './notifications'
import type { NotificationItem } from '../api/endpoints/notifications'

function item(id: number, read = false): NotificationItem {
    return {
        id,
        at: '2026-10-25T09:14:02Z',
        agent_id: 'scribe',
        category: 'task_run',
        tone: 'default',
        text: `Notification ${id}`,
        href: '/scribe/tasks',
        read,
    }
}

describe('notifications helpers', () => {
    it('merges a polled page at the top without duplicating older rows', () => {
        const existing = [item(5), item(4), item(3)]
        const page = [item(7), item(6), item(5, true)]
        const merged = mergePage(existing, page, 'all')
        expect(merged.map((i) => i.id)).toEqual([7, 6, 5, 4, 3])
        expect(merged.find((i) => i.id === 5)?.read).toBe(true)
    })

    it('keeps only rows the selected filter admits', () => {
        const existing = [item(3), item(2)]
        expect(mergePage(existing, [item(5, true), item(4)], 'unread').map((i) => i.id)).toEqual([4, 3, 2])
        expect(mergePage(existing, [item(5, true), item(4)], 'read').map((i) => i.id)).toEqual([5])
    })

    it('drops a row from Unread when it is read, and from Read when it is unread', () => {
        expect(applyRead([item(2), item(1)], 2, true, 'unread').map((i) => i.id)).toEqual([1])
        expect(applyRead([item(2, true), item(1)], 2, false, 'read').map((i) => i.id)).toEqual([1])
        expect(applyRead([item(2), item(1)], 2, true, 'all')[0]).toMatchObject({ id: 2, read: true })
    })

    it('marks every loaded row read and empties Unread', () => {
        expect(applyAllRead([item(2), item(1)], 'all').every((i) => i.read)).toBe(true)
        expect(applyAllRead([item(2), item(1)], 'unread')).toEqual([])
    })

    it('states the count and busy state in words', () => {
        expect(entryLabel(3)).toBe('Notifications, 3 unread')
        expect(entryLabel(0)).toBe('Notifications')
    })

    it('knows the conversation being looked at', () => {
        const reply = { ...item(9), category: 'chat_reply' as const, href: '/scribe/chat/t1' }
        expect(isViewing(reply, '/scribe/chat/t1')).toBe(true)
        expect(isViewing(reply, '/scribe/chat/t1/')).toBe(true)
        expect(isViewing(reply, '/scribe/chat/t2')).toBe(false)
        expect(isViewing(reply, '/scribe/core')).toBe(false)
        expect(isViewing(reply, null)).toBe(false)
        // Other categories are never the conversation on screen.
        expect(isViewing(item(1), '/scribe/chat/t1')).toBe(false)
    })

    it('counts an app conversation on its app, however it is addressed', () => {
        const chat = (href: string, unread: number) => ({ agent_id: 'scribe', href, unread })
        const chats = [
            chat('/scribe/chat/t1', 2),
            chat('/scribe/chat/t2?channel=vizier-webui-ap_1', 3),
            chat('/scribe/chat/t3?channel=app__ap_1', 1),
            chat('/apps/ap_2/t4', 4),
            // A screen's own side channel is not an app's.
            chat('/scribe/chat/t5?channel=vizier-webui-notes', 5),
        ]
        expect(unreadByAgent(chats)).toEqual({ scribe: 7 })
        expect(unreadByApp(chats)).toEqual({ ap_1: 4, ap_2: 4 })
    })

    it('opens an app conversation beside its app', () => {
        expect(notificationHref('/scribe/chat/t1?channel=vizier-webui-ap_1')).toBe('/apps/ap_1/t1')
        expect(notificationHref('/scribe/chat/t1?channel=app__ap_1')).toBe('/apps/ap_1/t1')
        expect(notificationHref('/apps/ap_1/t1')).toBe('/apps/ap_1/t1')
        expect(notificationHref('/scribe/chat/t1')).toBe('/scribe/chat/t1')
        expect(notificationHref('/scribe/chat/t1?channel=vizier-webui-notes')).toBe(
            '/scribe/chat/t1?channel=vizier-webui-notes'
        )
    })

    it('sees the app and chat spellings of one conversation as one place', () => {
        expect(samePath('/scribe/chat/t1?channel=vizier-webui-ap_1', '/apps/ap_1/t1')).toBe(true)
        expect(samePath('/scribe/chat/t1?channel=app__ap_1', '/scribe/chat/t1?channel=vizier-webui-ap_1')).toBe(true)
        expect(samePath('/scribe/chat/t1', '/apps/ap_1/t1')).toBe(false)
        expect(samePath('/apps/ap_1/t1', '/apps/ap_1/t2')).toBe(false)
    })

    it('knows an app conversation being looked at, beside its app or away from it', () => {
        const reply = {
            ...item(9),
            category: 'chat_reply' as const,
            href: '/scribe/chat/t1?channel=vizier-webui-ap_1',
        }
        expect(isViewing(reply, '/apps/ap_1/t1')).toBe(true)
        expect(isViewing(reply, '/scribe/chat/t1?channel=vizier-webui-ap_1')).toBe(true)
        expect(isViewing(reply, '/scribe/chat/t1')).toBe(false)
        expect(isViewing(reply, '/apps/ap_1/t2')).toBe(false)
    })

    it('filters by read state', () => {
        expect(belongs('all', item(1, true))).toBe(true)
        expect(belongs('unread', item(1, false))).toBe(true)
        expect(belongs('unread', item(1, true))).toBe(false)
        expect(belongs('read', item(1, true))).toBe(true)
        expect(belongs('read', item(1, false))).toBe(false)
    })
})
