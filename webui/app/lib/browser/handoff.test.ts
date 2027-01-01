import { beforeEach, describe, expect, it, vi } from 'vitest'

const browser = {
    takeOver: vi.fn(async () => {}),
    handBack: vi.fn(async () => ({ page: { url: 'https://fares.example/account', title: 'Account', tab: 't1' } })),
}
const transport: { desktop?: { browser: typeof browser } } = { desktop: { browser } }
vi.mock('../../api/transport', () => ({ transport }))

const { cardMode, decline, handBack, releaseForMessage, takeOver, wasReleased, DECLINED, HANDED_BACK } = await import('./handoff')
const { liveBrowser, patchBrowser, applyFrame } = await import('./live')

const key = { agentId: 'a', topicId: 't' }

const context = () => ({
    key,
    ask: {
        call: { callId: 'ask', name: 'browser_ask_person', category: 'browser', tool: 'ask_person', args: {}, live: false, state: { need: 'sign_in' } },
        handoff: 'waiting' as const,
        reason: 'Sign in',
    },
    saveState: vi.fn(),
    sendEvent: vi.fn(),
    stopTurn: vi.fn(),
})

beforeEach(() => {
    browser.takeOver.mockClear()
    browser.handBack.mockClear()
})

describe('the hand-off', () => {
    it('stops the turn and records that the person is driving', async () => {
        const ctx = context()
        await takeOver(ctx)
        expect(ctx.stopTurn).toHaveBeenCalled()
        expect(browser.takeOver).toHaveBeenCalledWith(key)
        expect(liveBrowser(key)?.state).toBe('driving')
        expect(ctx.saveState).toHaveBeenCalledWith(expect.objectContaining({ handoff: 'driving', need: 'sign_in' }))
        expect(ctx.sendEvent).not.toHaveBeenCalled()
    })

    it('tells the agent where the person left the page', async () => {
        const ctx = context()
        await handBack(ctx)
        expect(ctx.saveState).toHaveBeenCalledWith(expect.objectContaining({ handoff: 'handed_back' }))
        expect(ctx.sendEvent).toHaveBeenCalledWith(HANDED_BACK, { url: 'https://fares.example/account', title: 'Account' })
        expect(liveBrowser(key)?.releasedHere).toBe(true)
    })

    it('tells the agent the person declined', async () => {
        const ctx = context()
        await decline(ctx)
        expect(ctx.saveState).toHaveBeenCalledWith(expect.objectContaining({ handoff: 'declined' }))
        expect(ctx.sendEvent).toHaveBeenCalledWith(DECLINED, {})
    })

    it('is declined from a device without the browser, only while it waits', async () => {
        transport.desktop = undefined
        try {
            const waiting = context()
            Object.assign(waiting.ask.call.state, { handoff: 'waiting' })
            await decline(waiting)
            expect(waiting.saveState).toHaveBeenCalledWith(expect.objectContaining({ handoff: 'declined' }))
            expect(waiting.sendEvent).toHaveBeenCalledWith(DECLINED, {})
            const answered = context()
            Object.assign(answered.ask.call.state, { handoff: 'handed_back' })
            await decline(answered)
            expect(answered.saveState).not.toHaveBeenCalled()
            expect(answered.sendEvent).not.toHaveBeenCalled()
        } finally {
            transport.desktop = { browser }
        }
    })

    it('gives the browser back for a typed message, only while driving', () => {
        patchBrowser(key, { state: 'idle' })
        releaseForMessage(key)
        expect(browser.handBack).not.toHaveBeenCalled()
        patchBrowser(key, { state: 'driving' })
        releaseForMessage(key)
        expect(browser.handBack).toHaveBeenCalledWith(key)
        expect(liveBrowser(key)).toMatchObject({ state: 'idle', releasedHere: true })
    })

    it('brings the agent to the page the person is on with a message, unless it is at work', () => {
        patchBrowser(key, { state: 'idle', shared: true })
        releaseForMessage(key, true)
        expect(browser.handBack).not.toHaveBeenCalled()
        releaseForMessage(key)
        expect(browser.handBack).toHaveBeenCalledWith(key)
        patchBrowser(key, { shared: undefined })
    })

    it('shows the card by who has the browser', () => {
        expect(cardMode('idle', 'waiting', false)).toBe('waiting')
        expect(cardMode('driving', 'waiting', false)).toBe('driving')
        expect(cardMode('closed', 'waiting', false)).toBe('closed')
        expect(cardMode('idle', 'handed_back', true)).toBe('working')
        expect(cardMode('idle', 'declined', false)).toBe('idle')
        expect(wasReleased('driving', 'idle')).toBe(true)
        expect(wasReleased('waiting', 'idle')).toBe(false)
    })

    it('keeps nothing of a closed browser', () => {
        const shown = applyFrame({}, { kind: 'frame', jpeg: 'AA==', w: 10, h: 5, at: '' })
        expect(shown.frame?.src).toBe('data:image/jpeg;base64,AA==')
        expect(applyFrame(shown, { kind: 'state', state: 'closed' })).toEqual({ state: 'closed' })
    })
})
