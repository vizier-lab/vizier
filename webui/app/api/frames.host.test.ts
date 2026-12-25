import { describe, expect, it } from 'vitest'
import { classifyFrame } from './frames'

describe('client_host frames', () => {
    it('are told apart from calls and replies', () => {
        const host = { host_id: 'h1', name: 'MacBook Pro', lends: ['Web browser'], state: 'connected', fresh_ms: 45000 }
        expect(classifyFrame({ client_host: host })).toEqual({ kind: 'client_host', host })
        expect(classifyFrame({ client_host: 'x' })).toBeNull()
    })
})
