import { describe, expect, it, vi } from 'vitest'
import { targetHref } from './targets'

vi.mock('../../api/transport', () => ({ transport: { authMode: 'http' } }))

const to = (route: string, params: Record<string, string>, apps?: Parameters<typeof targetHref>[1]) => targetHref({ route, params: { agent: 'pele', ...params } }, apps)

describe('where a result opens', () => {
    it('opens a WebUI chat, at the message when there is one', () => {
        expect(to('chat', { channel: 'http__ana__vizier-webui', topic: 'q4' })).toBe('/pele/chat/q4')
        expect(to('chat', { channel: 'http__ana__vizier-webui', topic: 'q4', at: '01J' })).toBe('/pele/chat/q4?at=01J')
    })

    it('opens a platform conversation read-only, a consultation by its topic', () => {
        expect(to('chat', { channel: 'discord__12', at: 'm' })).toBe('/pele/chat/read?channel=discord__12&at=m')
        expect(to('chat', { channel: 'consultation__mara', topic: 't1' })).toBe('/pele/chat/read?channel=consultation__mara&topic=t1')
    })

    it('opens an app conversation beside its app only while something drives it', () => {
        const params = { channel: 'app__ana__lists', topic: 't', at: 'm' }
        expect(to('chat', params, [{ id: 'lists', driver: { agent_id: 'pele' } }])).toBe('/apps/lists/t?at=m')
        expect(to('chat', params, [])).toBe('/pele/chat/t?channel=app__lists&at=m')
    })

    it('opens each page on the thing found', () => {
        expect(to('memory', { bundle: 'work', path: 'vendors/acme.md' })).toBe('/pele/memory/work/vendors/acme')
        expect(to('artifacts', { artifact: 'q4 report.pdf' })).toBe('/pele/artifacts?artifact=q4%20report.pdf')
        expect(to('skills', { skill: 'code-review' })).toBe('/pele/skills/code-review')
        expect(to('functions', { function: 'fx' })).toBe('/pele/functions/fx')
        expect(to('schedules', { task: 'daily' })).toBe('/pele/tasks/daily')
        expect(to('triggers', { trigger: 'inbox' })).toBe('/pele/triggers/inbox')
        expect(to('connections', { family: 'mcp' })).toBe('/pele/connections/mcp')
        expect(to('connections', { family: 'addon' })).toBe('/pele/connections/addons')
    })

    it('opens nothing it does not know', () => {
        expect(to('journal', {})).toBeUndefined()
        expect(targetHref({ route: 'chat', params: {} })).toBeUndefined()
    })
})
