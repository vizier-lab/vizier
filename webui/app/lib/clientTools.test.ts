import { describe, expect, it } from 'vitest'
import { declaredClientTools, findClientTool, handleClientCall, registerClientTool, withFiles } from './clientTools'

describe('retired client tools', () => {
    it('are not declared to the agent but still resolve for drawing saved calls', () => {
        const stop = registerClientTool({
            declare: false,
            definition: { name: 'old_tool', category: 'legacy_ui', description: 'Retired', input_schema: { type: 'object' } },
            handle: () => null,
        })
        expect(declaredClientTools().client_tools.some((t) => t.name === 'old_tool')).toBe(false)
        expect(findClientTool('legacy_ui', 'old_tool')).toBeDefined()
        stop()
    })

    it('declares an ordinary tool', () => {
        const stop = registerClientTool({
            definition: { name: 'new_tool', category: 'legacy_ui', description: 'Live', input_schema: { type: 'object' }, ends_turn: true },
            handle: () => null,
        })
        const declared = declaredClientTools().client_tools.find((t) => t.name === 'new_tool')
        expect(declared?.ends_turn).toBe(true)
        stop()
    })
})

describe('per-agent tools and result files', () => {
    const definition = { name: 'camera', category: 'lens', description: 'x', input_schema: { type: 'object' as const } }

    it('offers a tool only to the agents it says', () => {
        const stop = registerClientTool({ definition, handle: () => null, offered: (agent) => agent === 'seer' })
        const names = (topic: string) => declaredClientTools(topic).client_tools.map((t) => t.name)
        expect(names('seer/main')).toContain('camera')
        expect(names('other/main')).not.toContain('camera')
        stop()
    })

    it("sends a handle's files beside its result, and leaves a tool's own `files` field alone", async () => {
        const ctx = { callId: 'c', agentId: 'a', topicId: 't', sendEvent: () => {}, saveState: () => {} }
        const frame = { call_id: 'c', name: 'lens_camera', category: 'lens', tool: 'camera', arguments: {}, answer: true }
        let stop = registerClientTool({ definition, handle: () => withFiles({ ok: 1 }, [{ file_id: 'f', see: true }]) })
        expect(await handleClientCall(frame, ctx)).toEqual({ ok: { ok: 1 }, files: [{ file_id: 'f', see: true }] })
        stop()
        stop = registerClientTool({ definition, handle: () => ({ files: ['mine'] }) })
        expect(await handleClientCall(frame, ctx)).toEqual({ ok: { files: ['mine'] } })
        stop()
    })
})
