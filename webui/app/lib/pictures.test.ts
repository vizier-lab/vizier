import { beforeEach, describe, expect, it, vi } from 'vitest'

const fetchFile = vi.hoisted(() => vi.fn())
vi.mock('../api/transport', () => ({ API_BASE: '/api/v1', relativeToApi: (p: string) => p, transport: { fetchFile } }))

import { loadPicture } from './pictures'

const answer = (status: number, body = '') => new Response(body, { status })
const asked = () => fetchFile.mock.calls.map((c) => c[0])

beforeEach(() => fetchFile.mockReset())

describe('loading a picture at the size it is drawn', () => {
    it('takes the small copy, however large the original is', async () => {
        fetchFile.mockResolvedValue(answer(200, 'small'))
        const blob = await loadPicture({ name: 'a.jpg', size: 50_000_000, path: '/files/a' }, 'card', { limit: 10 })
        expect(await blob!.text()).toBe('small')
        expect(asked()).toEqual(['/files/a?size=card'])
    })

    it('takes the original where the server makes no copy', async () => {
        fetchFile.mockResolvedValueOnce(answer(415)).mockResolvedValueOnce(answer(200, 'original'))
        const blob = await loadPicture({ name: 'a.png', size: 5, path: '/files/a' }, 'card', { limit: 10 })
        expect(await blob!.text()).toBe('original')
        expect(asked()).toEqual(['/files/a?size=card', '/files/a'])
    })

    it('leaves an original over the limit alone', async () => {
        fetchFile.mockResolvedValue(answer(415))
        expect(await loadPicture({ name: 'a.png', size: 11, path: '/files/a' }, 'card', { limit: 10 })).toBeNull()
        expect(asked()).toEqual(['/files/a?size=card'])
    })

    it('never asks for a copy of a drawing', async () => {
        fetchFile.mockResolvedValue(answer(200, '<svg/>'))
        await loadPicture({ name: 'logo.svg', path: '/files/a' }, 'card')
        expect(asked()).toEqual(['/files/a'])
    })

    it('fails for a file that is gone, without asking for the original', async () => {
        fetchFile.mockResolvedValue(answer(404))
        await expect(loadPicture({ name: 'a.png', path: '/files/a' }, 'screen')).rejects.toThrow('404')
        expect(asked()).toHaveLength(1)
    })
})
