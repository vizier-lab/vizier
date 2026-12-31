// @vitest-environment happy-dom
import { DeliveryPictures, FileCard, PicturePreviews, PREVIEW_REST, UploadTile } from '@vizier/design'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true

let root: Root
let host: HTMLElement
const shown = () => document.querySelector('[role=tooltip]')?.textContent
const rest = (label: string) => restOn(document.querySelector(`[aria-label="${label}"]`)!)
const restOn = (on: Element) =>
    act(() => {
        on.dispatchEvent(new PointerEvent('pointerover', { bubbles: true, pointerType: 'mouse' }))
        vi.advanceTimersByTime(PREVIEW_REST)
    })
/** Nothing loads or has a layout here, so a picture is given its size. */
const size = (src: string, natural: [number, number], drawn: [number, number]) => {
    const img = document.querySelector(`img[data-picture-src][src="${src}"]`)!
    const values = { complete: true, naturalWidth: natural[0], naturalHeight: natural[1], clientWidth: drawn[0], clientHeight: drawn[1] }
    for (const [key, value] of Object.entries(values)) Object.defineProperty(img, key, { configurable: true, value })
}

beforeEach(() => {
    vi.useFakeTimers()
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
    act(() =>
        root.render(
            <PicturePreviews>
                <FileCard name="cover.png" size="1.2 MB" action="open" preview={{ kind: 'image', src: '/cover' }} />
                <FileCard name="icon.png" size="1 KB" action="open" preview={{ kind: 'image', src: '/icon' }} />
                <FileCard name="notes.md" size="2 KB" action="open" preview={{ kind: 'lines', text: '# Notes' }} />
                <DeliveryPictures onOpen={() => {}} pictures={['/wide', '/cropped'].map((src) => ({ src, name: `${src.slice(1)}.png` }))} />
                <UploadTile name="sending.png" amount="3 MB" picture="/sending" onRemove={() => {}} />
            </PicturePreviews>
        )
    )
    size('/cover', [480, 300], [130, 74])
    size('/icon', [32, 32], [130, 74])
    size('/wide', [2000, 1000], [500, 250])
    size('/cropped', [1000, 2000], [260, 240])
    size('/sending', [900, 600], [32, 32])
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
    vi.useRealTimers()
})

test('resting on a picture shows it whole, with its name, type and size', () => {
    rest('Open cover.png')
    expect(shown()).toBe('cover.pngPNG · 1.2 MB')
    expect(document.querySelector<HTMLImageElement>('[role=tooltip] img.picture-melt')!.style.height).toBe('225px')
})

test('a picture its card already shows whole, and a document, have no preview', () => {
    rest('Open icon.png')
    expect(shown()).toBeUndefined()
    rest('Open notes.md')
    expect(shown()).toBeUndefined()
})

test('a picture handed over has one when it is cropped, and a file in the message box when it is a picture', () => {
    rest('Open wide.png')
    expect(shown()).toBeUndefined()
    rest('Open cropped.png')
    expect(shown()).toBe('cropped.pngPNG')
    restOn(document.querySelector('[data-state=ready]')!)
    expect(shown()).toBe('sending.png3 MB')
})
