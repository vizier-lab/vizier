import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { SessionFileRecord } from '../../api/frames'

const fake = vi.hoisted(() => ({ files: new Map<string, Blob>(), fetchFile: vi.fn(), topicFiles: vi.fn(), topics: {} as Record<string, { files: unknown[] }>, full: false }))
vi.mock('../../stores/toasts', () => ({ toast: { error: vi.fn() } }))
vi.mock('../../api/transport', () => ({ transport: { fetchFile: fake.fetchFile } }))
vi.mock('../../api/endpoints/chat', () => ({ topicFiles: fake.topicFiles }))
vi.mock('../../stores/connection', () => ({ topicKey: (a: string, t: string) => `${a}/${t}` }))
vi.mock('../../stores/turns', () => ({ useTurns: { getState: () => ({ topics: fake.topics }) }, channelOf: () => 'app__7' }))
vi.mock('../pictureStore', () => ({
    pictureStore: {
        get: async (id: string) => fake.files.get(id) ?? null,
        put: async (id: string, file: Blob) => {
            if (fake.full) throw new Error('QuotaExceededError')
            fake.files.set(id, file)
        },
        delete: async (id: string) => void fake.files.delete(id),
    },
}))
vi.mock('../preparePicture', () => ({ preparePicture: async (file: File) => ({ file, width: 1920, height: 1080, moving: file.type === 'image/gif' }) }))

const CTX = { callId: 'c', agentId: 'linus', topicId: 't', sendEvent: () => {}, saveState: () => {} }
const record = (filename: string, mime_type: string, more: Partial<SessionFileRecord> = {}) =>
    ({ id: `r-${filename}`, file_id: `f-${filename}`, filename, mime_type, size: 1000, added_at: '2026-12-27T10:00:00Z', ...more }) as SessionFileRecord

let storage: Map<string, string>

async function start(saved?: object) {
    vi.resetModules()
    storage = new Map(saved ? [['vizier.background', JSON.stringify(saved)]] : [])
    vi.stubGlobal('window', { addEventListener: () => {}, removeEventListener: () => {} })
    vi.stubGlobal('localStorage', { getItem: (k: string) => storage.get(k) ?? null, setItem: (k: string, v: string) => void storage.set(k, v) })
    const { getBackground, setBackground } = await import('./interfaceBackground')
    const { useBackground } = await import('../../stores/background')
    return { get: getBackground, set: (args: Record<string, unknown>) => setBackground(args, CTX), useBackground }
}

beforeEach(() => {
    fake.files.clear()
    fake.topics = {}
    fake.full = false
    fake.fetchFile.mockReset().mockImplementation(async () => new Response(new Uint8Array(8)))
    fake.topicFiles.mockReset().mockResolvedValue({ items: [] })
})

describe('the background tools', () => {
    it('tell what there is and what is shown', async () => {
        const { get } = await start()
        const { current, built_in } = get()
        expect(current).toEqual({ background: 'none', show_on: 'home_and_chats', strength: 100, play: true })
        expect(built_in.map((s) => s.id)).toContain('colony')
    })

    it('show a built-in one, and keep what was not given', async () => {
        const { set } = await start({ shown: 'tide', strength: 60 })
        const { current } = await set({ background: 'hills', show_on: 'home' })
        expect(current).toMatchObject({ background: 'hills', show_on: 'home', strength: 60 })
        expect(JSON.parse(storage.get('vizier.background')!)).toMatchObject({ shown: 'hills', where: 'home', strength: 60 })
    })

    it('show a file of the conversation, the newest of its name', async () => {
        const { set, useBackground } = await start()
        fake.topics['linus/t'] = { files: [record('sky.gif', 'image/gif', { file_id: 'old' }), record('sky.gif', 'image/gif', { file_id: 'new', added_at: '2026-12-27T11:00:00Z' })] }
        const { current } = await set({ file: 'sky.gif', look: 'dots', position: { x: 0.1, y: 0.9 } })
        expect(fake.fetchFile.mock.calls[0][0]).toBe('/files/new')
        expect(current).toMatchObject({ background: 'picture', picture: { name: 'sky.gif', animated: true }, look: 'dots', position: { x: 0.1, y: 0.9 } })
        expect(fake.files.has(useBackground.getState().picture!.id)).toBe(true)
    })

    it('ask the server for a file the page has not loaded, on the conversation’s own channel', async () => {
        const { set } = await start()
        fake.topicFiles.mockResolvedValueOnce({ items: Array.from({ length: 100 }, (_, i) => record(`${i}.txt`, 'text/plain')) }).mockResolvedValueOnce({ items: [record('sea.png', 'image/png')] })
        await set({ file: 'sea.png' })
        expect(fake.topicFiles.mock.calls.map((c) => c.slice(2))).toEqual([[0, 100, 'app__7'], [100, 100, 'app__7']])
    })

    it('keep one picture, and go back to it after a built-in one', async () => {
        const { set } = await start()
        fake.topics['linus/t'] = { files: [record('a.png', 'image/png'), record('b.png', 'image/png')] }
        await set({ file: 'a.png' })
        await set({ file: 'b.png' })
        await vi.waitFor(() => expect(fake.files.size).toBe(1))
        await set({ background: 'aurora' })
        expect((await set({ background: 'picture' })).current).toMatchObject({ background: 'picture', picture: { name: 'b.png' } })
    })

    it.each([
        [{}, 'give background, file'],
        [{ background: 'volcano' }, 'background'],
        [{ strength: 5 }, 'strength'],
        [{ background: 'tide', file: 'a.png' }, 'not both'],
        [{ background: 'picture' }, 'no picture of their own'],
        [{ file: 'gone.png' }, 'no file named "gone.png"'],
        [{ file: 'talk.mp4' }, 'isn’t a picture'],
        [{ file: 'huge.png' }, 'over 20 MB'],
    ])('refuse %j and change nothing', async (args, message) => {
        const { set, get } = await start({ shown: 'tide' })
        fake.topics['linus/t'] = { files: [record('talk.mp4', 'video/mp4'), record('huge.png', 'image/png', { size: 30 * 1024 * 1024 })] }
        await expect(set(args)).rejects.toThrow(message)
        expect(get().current.background).toBe('tide')
        expect(fake.fetchFile).not.toHaveBeenCalled()
    })

    it('leave the old picture when the browser has no room for the new one', async () => {
        const { set, get } = await start()
        fake.topics['linus/t'] = { files: [record('a.png', 'image/png'), record('b.png', 'image/png')] }
        await set({ file: 'a.png' })
        fake.full = true
        await expect(set({ file: 'b.png' })).rejects.toThrow('no room')
        expect(get().current).toMatchObject({ background: 'picture', picture: { name: 'a.png' } })
        expect(fake.files.size).toBe(1)
    })
})
