import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import * as api from '../api/endpoints/rail'
import { tile, type Arrangement } from '../lib/rail/arrangement'
import { useRail } from './rail'
import { useToasts } from './toasts'

vi.mock('../api/endpoints/rail', () => ({
    getRail: vi.fn(),
    putRail: vi.fn(async (body) => ({ arrangement: body })),
}))

// The tests run without a browser: a plain stand-in for the one key the store reads.
const memory = new Map<string, string>()
vi.stubGlobal('localStorage', {
    getItem: (k: string) => memory.get(k) ?? null,
    setItem: (k: string, v: string) => void memory.set(k, v),
    removeItem: (k: string) => void memory.delete(k),
    clear: () => memory.clear(),
})

const saved: Arrangement = { agents: [tile('a'), tile('b')], apps: [tile('x')] }

beforeEach(() => {
    vi.useFakeTimers()
    vi.clearAllMocks()
    localStorage.clear()
    useToasts.setState({ items: [] })
    useRail.getState().reset()
    vi.mocked(api.getRail).mockResolvedValue({ arrangement: saved })
})

afterEach(() => vi.useRealTimers())

describe('loading', () => {
    it('shows what the server holds', async () => {
        await useRail.getState().load()
        expect(useRail.getState()).toMatchObject({ loaded: true, arrangement: saved })
    })

    it('counts a failed first load as loaded, with nothing saved', async () => {
        vi.mocked(api.getRail).mockRejectedValueOnce(new Error('down'))
        await useRail.getState().load()
        expect(useRail.getState()).toMatchObject({ loaded: true, arrangement: null })
    })
})

describe('saving', () => {
    it('shows a change before it is saved and saves it once after the last change', async () => {
        await useRail.getState().load()
        useRail.getState().apply('agents', [tile('b'), tile('a')])
        useRail.getState().apply('agents', [tile('b'), tile('a'), tile('c')])
        expect(useRail.getState().arrangement?.agents).toEqual([tile('b'), tile('a'), tile('c')])
        expect(api.putRail).not.toHaveBeenCalled()
        await vi.advanceTimersByTimeAsync(400)
        expect(api.putRail).toHaveBeenCalledTimes(1)
    })

    it('sends only the section that changed', async () => {
        await useRail.getState().load()
        useRail.getState().apply('agents', [tile('b'), tile('a')])
        await vi.advanceTimersByTimeAsync(400)
        expect(api.putRail).toHaveBeenCalledWith({ agents: [tile('b'), tile('a')] })
    })

    it('never sends which folders are open', async () => {
        await useRail.getState().load()
        useRail.getState().toggleFolder('f_1')
        expect(useRail.getState().open).toEqual(['f_1'])
        await vi.advanceTimersByTimeAsync(1000)
        expect(api.putRail).not.toHaveBeenCalled()
        useRail.getState().toggleFolder('f_1')
        expect(useRail.getState().open).toEqual([])
    })

    it('tells the person and shows what the server holds when a save fails', async () => {
        await useRail.getState().load()
        vi.mocked(api.putRail).mockRejectedValueOnce(new Error('offline'))
        useRail.getState().apply('agents', [tile('b'), tile('a')])
        await vi.advanceTimersByTimeAsync(400)
        expect(useToasts.getState().items.map((t) => t.title)).toEqual(['Couldn’t save the rail'])
        expect(useRail.getState().arrangement).toEqual(saved)
    })
})

describe('a section that is not shown', () => {
    it('is kept as it is when only the other one changes', async () => {
        await useRail.getState().load()
        useRail.getState().apply('agents', [tile('b'), tile('a')])
        await vi.advanceTimersByTimeAsync(400)
        expect(api.putRail).toHaveBeenCalledWith({ agents: [tile('b'), tile('a')] })
        expect(useRail.getState().arrangement?.apps).toEqual(saved.apps)
    })

    it('saves a change made after a failed first load', async () => {
        vi.mocked(api.getRail).mockRejectedValueOnce(new Error('down'))
        await useRail.getState().load()
        useRail.getState().apply('apps', [tile('x')])
        await vi.advanceTimersByTimeAsync(400)
        expect(api.putRail).toHaveBeenCalledWith({ apps: [tile('x')] })
    })
})

describe('the old browser order', () => {
    beforeEach(() => vi.mocked(api.getRail).mockResolvedValue({ arrangement: null }))

    it('is adopted once and then removed', async () => {
        localStorage.setItem('vizier.rail.order', JSON.stringify(['kite', 'orion', 'app:notes']))
        await useRail.getState().load()
        expect(api.putRail).toHaveBeenCalledWith({ agents: [tile('kite'), tile('orion')], apps: [tile('notes')] })
        expect(useRail.getState().arrangement?.agents).toEqual([tile('kite'), tile('orion')])
        expect(localStorage.getItem('vizier.rail.order')).toBeNull()
    })

    it('stays when the save fails, and is still shown', async () => {
        localStorage.setItem('vizier.rail.order', JSON.stringify(['kite']))
        vi.mocked(api.putRail).mockRejectedValueOnce(new Error('offline'))
        await useRail.getState().load()
        expect(localStorage.getItem('vizier.rail.order')).not.toBeNull()
        expect(useRail.getState().arrangement?.agents).toEqual([tile('kite')])
    })

    it('is ignored when an arrangement is already saved', async () => {
        vi.mocked(api.getRail).mockResolvedValue({ arrangement: saved })
        localStorage.setItem('vizier.rail.order', JSON.stringify(['kite']))
        await useRail.getState().load()
        expect(api.putRail).not.toHaveBeenCalled()
        expect(localStorage.getItem('vizier.rail.order')).not.toBeNull()
        expect(useRail.getState().arrangement).toEqual(saved)
    })
})
