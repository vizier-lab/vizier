import { describe, expect, it } from 'vitest'
import type { Turn } from '../../api/frames'
import { renderClientCalls } from './ClientCalls'

const turn = (category: string) =>
    ({ key: 't', blocks: [], clientCalls: [{ callId: 'c', category, tool: 'guide', name: `${category}_guide`, args: {} }] }) as unknown as Turn

const context = () => ({ agentId: 'a', topicId: 't' }) as never

describe('renderClientCalls', () => {
    it("draws nothing for the calls of an app or a project, which the trail lists", () => {
        expect(renderClientCalls(turn('app'), false, context)).toBeNull()
        expect(renderClientCalls(turn('app_page'), false, context)).toBeNull()
        expect(renderClientCalls(turn('project'), false, context)).toBeNull()
    })

    it('draws a chip for a tool this client does not know', () => {
        expect(renderClientCalls(turn('elsewhere'), false, context)).not.toBeNull()
    })
})
