import { beforeEach, describe, expect, it } from 'vitest'
import type { VizierAttachment } from '../../api/frames'
import { useDrafts, type DraftFile } from '../../stores/chatDrafts'
import { CallBox } from './box'

const KEY = 'box'
const file = (id: number, stored = true): DraftFile => ({
    id,
    file: new File(['x'], `${id}.txt`),
    state: stored ? 'sent' : 'sending',
    sent: 0,
    ...(stored ? { attachment: { filename: `${id}.txt`, content: { local: `/files/${id}` } } as VizierAttachment } : {}),
})
const quote = { kind: 'quote' as const, text: 'the second line' }
const names = (parts: { attachments?: object[] }) => (parts.attachments as VizierAttachment[] | undefined)?.map((a) => a.filename)
const left = () => ({ files: useDrafts.getState().files[KEY].map((f) => f.id), references: useDrafts.getState().references[KEY] })

beforeEach(() => {
    useDrafts.setState({ text: { [KEY]: 'half a thought' }, files: { [KEY]: [file(1), file(2, false)] }, references: { [KEY]: [quote] } })
})

describe('what a sentence takes from the message box', () => {
    it('takes stored files and references, and leaves the box as it is until the server answers', () => {
        const box = new CallBox()
        const parts = box.take('u-1', KEY)
        expect(names(parts)).toEqual(['1.txt'])
        expect(parts.references).toEqual([quote])
        expect(left()).toEqual({ files: [1, 2], references: [quote] })
    })

    it('empties exactly what it carried, and keeps what is typed', () => {
        const box = new CallBox()
        box.take('u-1', KEY)
        useDrafts.getState().setFiles(KEY, (all) => [...all, file(3)])
        box.settle('u-1', true, KEY)
        expect(left()).toEqual({ files: [2, 3], references: [] })
        expect(useDrafts.getState().text[KEY]).toBe('half a thought')
    })

    it('keeps everything for a cough, a refusal and an older server, and gives it to the next sentence', () => {
        const box = new CallBox()
        box.take('u-1', KEY)
        box.settle('u-1', false, KEY)
        expect(left()).toEqual({ files: [1, 2], references: [quote] })
        expect(names(box.take('u-2', KEY))).toEqual(['1.txt'])
    })

    it('gives nothing to two sentences at once', () => {
        const box = new CallBox()
        box.take('u-1', KEY)
        expect(box.take('u-2', KEY)).toEqual({ attachments: [], references: [] })
        // The first got no answer of its own; the second's says it never will.
        box.settle('u-2', true, KEY)
        expect(names(box.take('u-3', KEY))).toEqual(['1.txt'])
    })
})
