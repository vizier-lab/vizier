// @vitest-environment happy-dom
import { MotionGlobalConfig } from 'motion/react'
import { act, useState } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { transport } from '../../api/transport'
import { FilePreviewModal, type PreviewFile } from './FilePreviewModal'

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
MotionGlobalConfig.skipAnimations = true

const file = (name: string, mimeType: string, more?: Partial<PreviewFile>): PreviewFile => ({ key: name, name, mimeType, size: 2048, url: `/files/${name}`, ...more })
const FILES = [file('a.png', 'image/png'), file('b.png', 'image/png'), file('talk.mp3', 'audio/mpeg'), file('gone.png', 'image/png', { gone: true })]

let root: Root
let host: HTMLElement
let asked: string[]
/** Answers held back, by path. */
let held: Record<string, () => void>

function Opened({ start = 0 }: { start?: number }) {
    const [index, setIndex] = useState(start)
    return <FilePreviewModal files={FILES} index={index} onIndex={setIndex} onClose={() => {}} />
}
const open = (start?: number) => act(async () => root.render(<Opened start={start} />))
const button = (name: string) => document.querySelector<HTMLElement>(`button[aria-label="${name}"]`)
const press = (key: string, on: EventTarget = window) => act(async () => void on.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true })))
const current = () => document.querySelector('[aria-label=Files] [aria-current]')?.getAttribute('aria-label')
const drawn = () => [...document.querySelectorAll('[data-fitted] img')].map((n) => n.getAttribute('src'))
/** Nothing loads here, so the picture is given its size. */
const load = (src: string, width: number, height: number) =>
    act(async () => {
        const img = document.querySelector(`[data-fitted] img[src="${src}"]`)!
        Object.defineProperties(img, { naturalWidth: { value: width }, naturalHeight: { value: height } })
        img.dispatchEvent(new Event('load'))
    })

beforeEach(() => {
    asked = []
    held = {}
    let made = 0
    URL.createObjectURL = () => `blob:${++made}`
    URL.revokeObjectURL = () => {}
    vi.spyOn(transport, 'fetchFile').mockImplementation((path) => {
        asked.push(path)
        const answer = new Response(new Blob(['x']))
        return path.endsWith('size=screen') ? new Promise((done) => (held[path] = () => done(answer))) : Promise.resolve(answer)
    })
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
})
afterEach(async () => {
    await act(async () => root.unmount())
    host.remove()
    vi.restoreAllMocks()
})

test('the small copy shows until the picture is here', async () => {
    await open()
    const [small] = drawn()
    expect(drawn()).toHaveLength(1)
    await act(async () => held['/files/a.png?size=screen']())
    expect(drawn()).toHaveLength(2)
    expect(drawn()[0]).toBe(small)
})

test('each small copy is asked for once, and none for a file that has gone', async () => {
    await open()
    await press('ArrowRight')
    await press('ArrowLeft')
    expect(asked.filter((p) => p.endsWith('size=card')).sort()).toEqual(['/files/a.png?size=card', '/files/b.png?size=card'])
})

test('the strip and the arrow keys change the file', async () => {
    await open()
    expect(current()).toBe('a.png')
    await press('ArrowRight')
    expect(current()).toBe('b.png')
    await act(async () => button('talk.mp3')!.click())
    expect(current()).toBe('talk.mp3')
    expect(document.querySelector('[data-fitted]')).toBeNull()
})

test('the size is told for a whole picture, not for a copy of a larger one', async () => {
    await open()
    await act(async () => held['/files/a.png?size=screen']())
    await load(drawn()[1]!, 1600, 1000)
    expect(document.body.textContent).toContain('1600 × 1000')
    await press('ArrowRight')
    await act(async () => held['/files/b.png?size=screen']())
    await load(drawn()[1]!, 2560, 1000)
    expect(document.body.textContent).not.toContain('2560')
})

test('a file that has gone says so and offers no download', async () => {
    await open(3)
    expect(document.querySelector('[role=alert]')?.textContent).toContain('couldn’t be loaded')
    expect(button('Download')).toBeNull()
    expect(button('Close preview')).not.toBeNull()
})
