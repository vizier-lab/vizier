import { beforeEach, describe, expect, it, vi } from 'vitest'

const upload = vi.hoisted(() => vi.fn())
vi.mock('../api/transport', () => ({ transport: { upload } }))

import { fileSize, overLimit, sentOf, uploadFile } from './upload'

const MB = 1024 * 1024

beforeEach(() => upload.mockReset())

describe('uploading a file', () => {
    it('sends the file itself, under its name, and passes the progress and the signal on', async () => {
        upload.mockResolvedValue({ url: '/api/v1/files/abc' })
        const file = new File(['hello'], 'a b.txt', { type: 'text/plain' })
        const init = { onProgress: () => {}, signal: new AbortController().signal }
        expect(await uploadFile(file, init)).toEqual({ filename: 'a b.txt', content: { local: '/api/v1/files/abc' } })
        const [path, form, given] = upload.mock.calls[0]
        expect(path).toBe('/files/upload')
        expect(given).toBe(init)
        const sent = (form as FormData).get('file') as File
        expect([sent.name, await sent.text()]).toEqual(['a b.txt', 'hello'])
    })
})

describe('the limit of the server', () => {
    it('refuses only what is over it, by name', () => {
        expect(overLimit(25 * MB, 25 * MB)).toBeUndefined()
        expect(overLimit(25 * MB + 1, 25 * MB)).toBe('Over the 25 MB limit')
    })

    it('refuses nothing where there is none', () => {
        expect(overLimit(5000 * MB, null)).toBeUndefined()
    })
})

describe('how much has gone', () => {
    it('is said in the unit of the whole', () => {
        expect(sentOf(0, 4.8 * MB)).toBe('0.0 of 4.8 MB')
        expect(sentOf(80.6 * MB, 212 * MB)).toBe('81 of 212 MB')
        expect(sentOf(2048, 12 * 1024)).toBe('2 of 12 KB')
        expect(sentOf(0, 5)).toBe('0 of 5 B')
        expect(fileSize(4.8 * MB)).toBe('4.8 MB')
    })
})
