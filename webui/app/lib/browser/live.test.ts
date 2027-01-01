import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const resize = vi.fn()
const stop = vi.fn()
const watch = vi.fn(async (_key: unknown, _onFrame: unknown, _size?: { width: number; height: number }) => ({ watching: true, stop, resize }))
vi.mock('../../api/transport', () => ({ transport: { desktop: { browser: { watch } } } }))

const { applyFrame, largestView, viewBrowser, watchBrowser } = await import('./live')

const key = { agentId: 'a', topicId: 't' }

beforeEach(() => {
    vi.useFakeTimers()
    resize.mockClear()
    watch.mockClear()
})
afterEach(() => vi.useRealTimers())

describe('the size of the picture', () => {
    it('is the largest of the cards drawing it', () => {
        expect(largestView([{ width: 1280, height: 820 }, { width: 2000, height: 640 }])).toEqual({ width: 2000, height: 820 })
        expect(largestView([])).toBeUndefined()
    })

    it('is sent with the watch when a card said it first', async () => {
        viewBrowser(key, 'card-1', { width: 1280, height: 820 })
        const stopWatching = watchBrowser(key)
        await vi.runAllTimersAsync()
        expect(watch.mock.calls[0][2]).toEqual({ width: 1280, height: 820 })
        stopWatching()
        viewBrowser(key, 'card-1', undefined)
    })

    it('follows the cards once they settle, and drops a card that is gone', async () => {
        const stopWatching = watchBrowser(key)
        await vi.runAllTimersAsync()
        viewBrowser(key, 'inline', { width: 1280, height: 820 })
        viewBrowser(key, 'larger', { width: 2000, height: 1280 })
        expect(resize).not.toHaveBeenCalled()
        await vi.advanceTimersByTimeAsync(300)
        expect(resize).toHaveBeenCalledTimes(1)
        expect(resize).toHaveBeenLastCalledWith({ width: 2000, height: 1280 })
        viewBrowser(key, 'larger', undefined)
        await vi.advanceTimersByTimeAsync(300)
        expect(resize).toHaveBeenLastCalledWith({ width: 1280, height: 820 })
        stopWatching()
        viewBrowser(key, 'inline', undefined)
    })
})

describe('a browser the person shares', () => {
    const state = (shown: string) => ({ kind: 'state', state: 'idle', shared: true, shown, agent_tab: 't1' }) as const
    const frame = (tab: string) => ({ kind: 'frame', jpeg: tab, w: 1, h: 1, at: '', tab }) as const

    it('shows only the picture of the tab on screen', () => {
        let live = applyFrame(applyFrame({}, state('t1')), frame('t1'))
        expect(live.frame?.src).toContain('t1')
        live = applyFrame(live, state('t2'))
        expect(live.frame).toBeUndefined()
        expect(applyFrame(live, frame('t1')).frame).toBeUndefined()
        expect(applyFrame(live, frame('t2')).frame?.src).toContain('t2')
    })
})
