import { beforeEach, describe, expect, it, vi } from 'vitest'

const calls: string[] = []
let ok = true
vi.mock('../../api/endpoints/providers', async (orig) => ({
    ...(await orig<object>()),
    saveProvider: async () => {
        calls.push('save')
        return {}
    },
    testProvider: async (_id: string, body?: object) => {
        calls.push(body ? 'test-unsaved' : 'test-saved')
        return ok ? { ok: true } : { ok: false, error: 'invalid x-api-key' }
    },
}))

const { connectProvider } = await import('./ConnectForm')

beforeEach(() => {
    calls.length = 0
    ok = true
})

describe('connectProvider', () => {
    it('checks a key first on the first run, and saves nothing when it fails', async () => {
        ok = false
        const r = await connectProvider('anthropic', { api_key: 'bad' }, true)
        expect(r).toEqual({ saved: false, test: { ok: false, error: 'invalid x-api-key' } })
        expect(calls).toEqual(['test-unsaved'])
    })

    it('saves a key that works', async () => {
        expect((await connectProvider('anthropic', { api_key: 'good' }, true)).saved).toBe(true)
        expect(calls).toEqual(['test-unsaved', 'save'])
    })

    it('keeps the Settings order: save, then check', async () => {
        await connectProvider('anthropic', { api_key: 'k' }, false)
        expect(calls).toEqual(['save', 'test-saved'])
    })
})
