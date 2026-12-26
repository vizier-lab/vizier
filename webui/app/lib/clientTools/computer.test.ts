import { afterEach, describe, expect, it, vi } from 'vitest'

const call = vi.fn()
const upload = vi.fn()
vi.mock('../../api/transport', async (original) => ({
    ...(await original<object>()),
    transport: { desktop: { companion: { call } } },
}))
vi.mock('../../api/client', async (original) => ({ ...(await original<object>()), request: upload }))

const { useAgentAccess } = await import('../../stores/agentAccess')
const { computerCan, computerRequest, islandTools, recordedComputerTools } = await import('./computer')

const names = (can: { act: boolean; borrow: boolean }) => islandTools(can).map((t) => t.definition.name)
const ctx = { agentId: 'linus', topicId: 't1' } as Parameters<ReturnType<typeof islandTools>[number]['handle']>[1]

afterEach(() => vi.clearAllMocks())

describe('what an agent is offered', () => {
    it('is only looking and pointing until it may click and type', () => {
        expect(names({ act: false, borrow: false })).toEqual(['look', 'point', 'wait', 'ask_step'])
        expect(names({ act: true, borrow: false })).toContain('act')
        expect(names({ act: true, borrow: false })).not.toContain('input')
        expect(names({ act: true, borrow: true })).toContain('input')
    })

    it('leaves out borrowing where the system or the person does not allow it', () => {
        const status = { open: true, click_and_type: true, borrow_input: true } as Parameters<typeof computerCan>[0]
        expect(computerCan(status, true)).toEqual({ act: true, borrow: true })
        expect(computerCan(status, false).borrow).toBe(false)
        expect(computerCan({ open: false } as typeof status, true)).toEqual({ act: false, borrow: false })
    })

    it('declares nothing of it outside the island', () => {
        expect(recordedComputerTools().every((t) => t.declare === false)).toBe(true)
    })

    it('lets any chat ask, while Companion is on', () => {
        const request = computerRequest({})
        useAgentAccess.setState({ companion: false })
        expect(request.offered?.('linus')).toBe(false)
        useAgentAccess.setState({ companion: true })
        expect(request.offered?.('linus')).toBe(true)
        expect(request.definition.ends_turn).toBe(true)
    })
})

describe('a call', () => {
    const look = () => islandTools({ act: false, borrow: false })[0]

    it('goes to the shell with its conversation', async () => {
        call.mockResolvedValue({ ok: { text: 'hi' } })
        expect(await look().handle({ item: 'w1' }, ctx)).toEqual({ text: 'hi' })
        expect(call).toHaveBeenCalledWith({ agentId: 'linus', topicId: 't1' }, 'look', { item: 'w1' })
    })

    it('fails with the shell’s own words', async () => {
        call.mockResolvedValue({ error: 'stopped: the person stopped' })
        await expect(look().handle({}, ctx)).rejects.toThrow('stopped: the person stopped')
    })

    it('still answers when its picture could not be saved', async () => {
        vi.spyOn(console, 'warn').mockImplementation(() => {})
        call.mockResolvedValue({ ok: { text: 'hi' }, blobs: [{ name: 'a.png', mime: 'image/png', base64: '', see: true }] })
        upload.mockRejectedValue(new Error('offline'))
        expect(await look().handle({ picture: true }, ctx)).toEqual({ text: 'hi' })
    })
})
