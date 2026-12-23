import { describe, expect, it } from 'vitest'
import { declaredClientTools, findClientTool, registerTopicClientTools } from '../clientTools'
import { PageTools, toolDefinitions, type PageToolCall } from './pageTools'

const manifest = { tools: [{ name: 'highlight', description: 'Highlight a row.' }] }

describe('a page’s tools', () => {
    it('answers at once when no page handles the name', async () => {
        const bridge = new PageTools()
        await expect(bridge.call('highlight', {})).resolves.toMatchObject({ status: 'unavailable' })
        bridge.attach(() => {})
        await expect(bridge.call('highlight', {})).resolves.toMatchObject({ status: 'unavailable' })
    })

    it('sends a call to the page and returns what it answers', async () => {
        const bridge = new PageTools()
        const sent: PageToolCall[] = []
        bridge.attach((call) => sent.push(call))
        bridge.ready(['highlight'])
        const answer = bridge.call('highlight', { row: 2 })
        expect(sent).toMatchObject([{ name: 'highlight', input: { row: 2 } }])
        bridge.result(sent[0].id, { ok: true, value: 'done' })
        await expect(answer).resolves.toBe('done')
        const failing = bridge.call('highlight', {})
        bridge.result(sent[1].id, { ok: false, error: 'no such row' })
        await expect(failing).rejects.toThrow('no such row')
    })

    it('gives up on a call whose page goes away', async () => {
        const bridge = new PageTools()
        const detach = bridge.attach(() => {})
        bridge.ready(['highlight'])
        const answer = bridge.call('highlight', {})
        detach()
        await expect(answer).resolves.toMatchObject({ status: 'unavailable' })
    })

    it('are declared on their own conversation only', () => {
        const remove = registerTopicClientTools(
            'arc/t1',
            toolDefinitions(manifest).map((definition) => ({ definition, handle: () => 'ok' }))
        )
        expect(declaredClientTools('arc/t1').client_tools.map((t) => [t.category, t.name])).toEqual([['app_page', 'highlight']])
        expect(declaredClientTools('arc/t2').client_tools).toEqual([])
        expect(declaredClientTools().client_tools).toEqual([])
        expect(findClientTool('app_page', 'highlight', 'arc/t1')).toBeDefined()
        expect(findClientTool('app_page', 'highlight', 'arc/t2')).toBeUndefined()
        remove()
        expect(declaredClientTools('arc/t1').client_tools).toEqual([])
    })
})
