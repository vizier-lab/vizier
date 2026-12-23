import { describe, expect, it } from 'vitest'
import type { ConversationItem } from '../../api/endpoints/conversations'
import { appConversations } from './conversations'

const item = (topic: string, at: string, title = topic): ConversationItem => ({
    channel: 'http__ana__vizier-webui',
    kind: 'webui',
    title,
    place: '',
    topics: 1,
    last_activity: at,
    latest_topic: topic,
})

const items = [item('t1', '2026-11-20T10:00:00Z', 'Sunday rules'), item('t2', '2026-11-27T10:00:00Z', 'Weekly view'), item('t9', '2026-11-28T10:00:00Z')]

describe('appConversations', () => {
    it('lists only the app’s, newest first', () => {
        expect(appConversations(items, ['t1', 't2'], 't1').map((c) => c.topic)).toEqual(['t2', 't1'])
    })

    it('lists the open one before its first message', () => {
        expect(appConversations(items, ['t1'], 'new').map((c) => c.topic)).toEqual(['new', 't1'])
    })
})
