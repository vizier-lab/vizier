// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { useBackground } from '../../stores/background'
import { BackdropHost, PageBackdrop } from './PageBackdrop'

vi.mock('@vizier/design', async () => {
    const { useEffect } = await import('react')
    return {
        BackdropPanel: ({ backdrop, page, children }: { backdrop: unknown; page: string; children: React.ReactNode }) => (
            <div>
                {backdrop ? <Layer page={page} /> : null}
                {children}
            </div>
        ),
    }
    function Layer({ page }: { page: string }) {
        useEffect(() => void made(), [])
        return <i data-layer={page} />
    }
})

const made = vi.fn()
let root: Root
let box: HTMLElement
const layer = () => box.querySelector('[data-layer]')?.getAttribute('data-layer')
const show = (page: React.ReactNode) => act(() => root.render(<BackdropHost>{page}</BackdropHost>))

beforeEach(() => {
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    made.mockClear()
    useBackground.setState({ shown: 'tide', where: 'all' })
    box = document.createElement('div')
    root = createRoot(box)
})
afterEach(() => act(() => root.unmount()))

test('the background is kept when the page over it is built anew', () => {
    show(<PageBackdrop key="a" page="chat">a</PageBackdrop>)
    show(<PageBackdrop key="b" page="chat">b</PageBackdrop>)
    show(<PageBackdrop key="c" page="home">c</PageBackdrop>)
    expect(layer()).toBe('home')
    expect(made).toHaveBeenCalledTimes(1)
})

test('a page that is still loading keeps the background as it was', () => {
    show(<PageBackdrop key="a" page="new">a</PageBackdrop>)
    show(<PageBackdrop key="b">b</PageBackdrop>)
    expect(layer()).toBe('new')
})

test('other pages, an app’s chat and chats under "Home only" are plain', () => {
    show(<PageBackdrop key="a" page="chat">a</PageBackdrop>)
    show(<p>settings</p>)
    expect(layer()).toBeUndefined()
    show(<PageBackdrop key="b" page="chat" plain>b</PageBackdrop>)
    expect(layer()).toBeUndefined()
    act(() => useBackground.setState({ where: 'home' }))
    show(<PageBackdrop key="c" page="chat">c</PageBackdrop>)
    expect(layer()).toBeUndefined()
    show(<PageBackdrop key="d" page="home">d</PageBackdrop>)
    expect(layer()).toBe('home')
})
