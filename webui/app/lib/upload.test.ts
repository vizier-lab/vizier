import { describe, expect, it } from 'vitest'
import { uploadEach } from './upload'
import type { VizierAttachment } from '../api/frames'

/** The batch only carries the file through to the uploader, so a name is enough. */
const file = (name: string) => ({ name }) as File

const one = (name: string) => ({ id: 1, file: file(name), signal: new AbortController().signal })

const attachment = (name: string): VizierAttachment => ({
    filename: name,
    content: { local: `/api/v1/files/${name}` },
})

describe('a batch of uploads', () => {
    it('keeps the file that made it when another one fails', async () => {
        const outcomes = await uploadEach([one('a.png'), { ...one('b.png'), id: 2 }], async (f) => {
            if (f.name === 'b.png') throw new Error('too big')
            return attachment(f.name)
        })
        expect(outcomes[0].attachment?.filename).toBe('a.png')
        expect(outcomes[1].attachment).toBeUndefined()
        expect(outcomes[1].reason).toBe('too big')
    })

    it('says nothing about a file that was called off', async () => {
        const outcomes = await uploadEach([one('a.png')], async () => {
            const aborted = new Error('aborted')
            aborted.name = 'AbortError'
            throw aborted
        })
        expect(outcomes[0].attachment).toBeUndefined()
        expect(outcomes[0].reason).toBeUndefined()
    })

    it('keeps the order of the files it was given', async () => {
        const outcomes = await uploadEach(
            [one('a.png'), { ...one('b.png'), id: 2 }, { ...one('c.png'), id: 3 }],
            async (f) => attachment(f.name)
        )
        expect(outcomes.map((o) => o.id)).toEqual([1, 2, 3])
        expect(outcomes.map((o) => o.attachment?.filename)).toEqual(['a.png', 'b.png', 'c.png'])
    })
})
