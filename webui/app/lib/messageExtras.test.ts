import { afterEach, beforeEach, describe, expect, it } from 'vitest'


import { registerClientTool } from './clientTools'
import { withClientExtras } from './clientContext'
import { withMessage } from './liveVoice/outbox'
import { useConnection } from '../stores/connection'
import { useTurns } from '../stores/turns'

const sent: Record<string, unknown>[] = []
const choice = { model: { provider: 'anthropic', model: 'opus' }, effort: 'high' as const }
const attachments = [{ filename: 'plan.pdf', content: { local: '/files/1' } }]
const references = [{ kind: 'file' as const, name: 'plan.pdf' }]

let off = () => {}
const realSend = useConnection.getState().send
beforeEach(() => {
    sent.length = 0
    off = registerClientTool({ definition: { name: 'pick_color', description: 'Pick one', input_schema: { type: 'object' } }, handle: () => 'red' })
    // What reaches the socket, with what the connection adds to it.
    useConnection.setState({ send: (agentId, topicId, frame) => !!sent.push(withClientExtras(frame, `${agentId}/${topicId}`) as Record<string, unknown>) })
})
afterEach(() => {
    off()
    useConnection.setState({ send: realSend })
})

describe('a sentence said in a call', () => {
    it('carries what the same message carries when it is typed', () => {
        useTurns.getState().send('oz', 't', 'hello', attachments, false, choice, false, references)
        const call = withMessage((frame) => useConnection.getState().send('oz', 't', frame), { parts: () => ({ choice, attachments, references }) })
        call({ live_voice_utterance_end: { utterance_id: 'u-1' } })

        // The server says who sent it, when, and what the words were.
        const { timestamp: _t, user: _u, content: _c, ...typed } = sent[0]
        const { utterance_id: _id, ...spoken } = sent[1].live_voice_utterance_end as Record<string, unknown>
        expect(spoken).toEqual(typed)
        expect(Object.keys(typed).sort()).toEqual(['attachments', 'client_categories', 'client_context', 'client_tools', 'effort_override', 'metadata', 'model_override'])
    })
})
