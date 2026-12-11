import { describe, expect, it } from 'vitest'
import { handoff } from './handoff'

describe('the Home handoff', () => {
    it('is taken once, by the chat it was meant for', () => {
        handoff.put({ agentId: 'talos', topicId: 't1', text: 'hello', attachments: [], spoken: false })
        expect(handoff.take('talos', 't2')).toBeUndefined()
        expect(handoff.take('talos', 't1')?.text).toBe('hello')
        expect(handoff.take('talos', 't1')).toBeUndefined()
    })
})
