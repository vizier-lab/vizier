import { describe, expect, it } from 'vitest'
import type { ConversationItem } from '../../api/endpoints/conversations'
import { appConversations } from './conversations'

const item = (channel: string, topic: string, at: string, title = topic): ConversationItem => ({
    channel,
    kind: channel.startsWith('app__') ? 'app' : 'webui',
    title,
    place: '',
    topics: 1,
    last_activity: at,
    latest_topic: topic,
})

const items = [
    item('app__ana__ap_1', 't1', '2026-11-20T10:00:00Z', 'Sunday rules'),
    item('app__ana__ap_1', 't2', '2026-11-27T10:00:00Z', 'Weekly view'),
    item('app__ana__ap_1', 'sched-weekly-review', '2026-11-22T10:00:00Z'),
    item('app__ana__ap_2', 'other', '2026-11-28T10:00:00Z'),
    item('http__ana__vizier-webui', 't9', '2026-11-28T10:00:00Z'),
]

describe('appConversations', () => {
    it('keeps only the app’s, newest first, with schedules apart', () => {
        const { own, scheduled } = appConversations(items, 'ap_1', 't2')
        expect(own.map((c) => c.topic)).toEqual(['t2', 't1'])
        expect(scheduled.map((c) => c.title)).toEqual(['weekly-review'])
    })
    it('lists the open conversation first while it is empty', () => {
        const { own } = appConversations(items, 'ap_1', 'new')
        expect(own.map((c) => c.topic)).toEqual(['new', 't2', 't1'])
        expect(own[0].at).toBeUndefined()
    })
})
