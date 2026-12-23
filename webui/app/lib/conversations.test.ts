import { describe, expect, it } from 'vitest'
import type { ConversationItem } from '../api/endpoints/conversations'
import { conversationHref, dayGroup, isCurrentConversation, outsideApp, rowTime, sections, sidebarTime } from './conversations'

const now = new Date(2026, 9, 23, 12, 0)
const item = (channel: string, kind: ConversationItem['kind'], at: Date, topic = ''): ConversationItem => ({
    channel, kind, title: channel, place: '', topics: 1, last_activity: at.toISOString(), latest_topic: topic,
})

describe('sections', () => {
    it('groups by day, newest first within the order given, and drops empty ones', () => {
        const groups = sections(
            [
                item('a', 'webui', new Date(2026, 9, 23, 9, 0)),
                item('b', 'discord', new Date(2026, 9, 22, 20, 0)),
                item('c', 'telegram', new Date(2026, 9, 1, 8, 0)),
                item('d', 'webui', new Date(2026, 9, 23, 8, 0)),
            ],
            now
        )
        expect(groups.map((g) => [g.label, g.items.map((i) => i.channel)])).toEqual([
            ['Today', ['a', 'd']],
            ['Yesterday', ['b']],
            ['Older', ['c']],
        ])
        expect(sections([item('a', 'webui', new Date(2026, 9, 23, 9, 0))], now).map((g) => g.label)).toEqual(['Today'])
    })
})

describe('times', () => {
    it('is a clock for recent rows and a date for old ones', () => {
        expect(rowTime(new Date(2026, 9, 23, 14, 2).toISOString(), now)).toBe('14:02')
        expect(rowTime(new Date(2026, 9, 5, 14, 2).toISOString(), now)).toBe('Oct 5')
        expect(dayGroup(new Date(2026, 9, 22, 1, 0).toISOString(), now)).toBe('Yesterday')
    })
})

describe('sidebarTime', () => {
    it('takes an ISO string or milliseconds', () => {
        const at = new Date(2026, 9, 23, 10, 0)
        expect(sidebarTime(at.toISOString(), now)).toBe('2h')
        expect(sidebarTime(at.getTime(), now)).toBe('2h')
    })
})

describe('conversationHref', () => {
    it('opens a WebUI topic in the chat and anything else read-only', () => {
        expect(conversationHref('scribe', item('http__ana__vizier-webui', 'webui', now, 't 1'))).toBe('/scribe/chat/t%201')
        expect(conversationHref('scribe', item('discord__42', 'discord', now))).toBe('/scribe/chat/read?channel=discord__42')
    })
})

describe('an app’s conversations', () => {
    const at = new Date(2026, 9, 23, 9, 0)
    const live = item('app__ada__ap_1', 'app', at, 't 1')
        const side = item('http__ada__vizier-webui-ap_1', 'app', at, 't 1')
        expect(conversationHref('arc', side)).toBe('/arc/chat/t%201?channel=vizier-webui-ap_1')
        expect(isCurrentConversation(side, { topic: 't 1', channel: 'vizier-webui-ap_1' })).toBe(true)

    it('open in the agent’s chat, on the channel they were held on', () => {
        expect(conversationHref('arc', live)).toBe('/arc/chat/t%201?channel=app__ap_1')
    })
    it('are recognised from the address of one outside its app', () => {
        expect(outsideApp(new URLSearchParams('channel=app__ap_1'))).toBe('app__ap_1')
        expect(outsideApp(new URLSearchParams('channel=vizier-webui-ap_1'))).toBe('vizier-webui-ap_1')
        for (const search of ['', 'channel=app__', 'channel=vizier-webui-', 'channel=vizier-webui', 'channel=discord__1', 'channel=project__p']) expect(outsideApp(new URLSearchParams(search))).toBeNull()
    })
    it('are the one on screen only under their own channel', () => {
        expect(isCurrentConversation(live, { topic: 't 1', channel: 'app__ap_1' })).toBe(true)
        expect(isCurrentConversation(live, { topic: 't 1', channel: 'app__ap_2' })).toBe(false)
        expect(isCurrentConversation(live, { topic: 't 1' })).toBe(false)
        expect(isCurrentConversation(item('http__ada__vizier-webui', 'webui', at, 't 1'), { topic: 't 1', channel: 'app__ap_1' })).toBe(false)
    })
    it('leave the others as they were', () => {
        expect(isCurrentConversation(item('http__ada__vizier-webui', 'webui', at, 'a'), { topic: 'a' })).toBe(true)
        expect(isCurrentConversation(item('discord__1', 'discord', at), { channel: 'discord__1' })).toBe(true)
    })
})
