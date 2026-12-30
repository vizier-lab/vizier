// @vitest-environment happy-dom
import { AgentPortraits, PORTRAIT_REST, PORTRAIT_REST_TILE } from '@vizier/design'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true

let root: Root
let host: HTMLElement
const faces = (off = false) => (
    <AgentPortraits cardFor={(id) => (id === 'stranger' ? null : `card ${id}`)}>
        <div id="list">
            <a id="tile" data-agent="oz">
                <span id="face" data-agent="oz">1</span>
            </a>
            <span id="name" data-agent="nancy">2</span>
            <span id="stranger" data-agent="stranger">3</span>
            <div {...(off ? { 'data-no-portrait': '' } : {})}>
                <span id="chosen" data-agent="oz">4</span>
            </div>
        </div>
    </AgentPortraits>
)
const shown = () => [...document.querySelectorAll('[role=tooltip]')].map((n) => n.textContent)
const wait = (ms: number) => act(() => void vi.advanceTimersByTime(ms))
const point = (from: string | null, to: string | null, pointerType = 'mouse') =>
    act(() => {
        const at = (id: string | null) => (id ? document.getElementById(id)! : document.body)
        at(from).dispatchEvent(new PointerEvent('pointerout', { bubbles: true, relatedTarget: at(to), pointerType }))
        at(to).dispatchEvent(new PointerEvent('pointerover', { bubbles: true, relatedTarget: at(from), pointerType }))
    })

beforeEach(() => {
    vi.useFakeTimers()
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
    act(() => root.render(faces()))
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
    vi.useRealTimers()
})

test('a card shows once the pointer rests, and goes when it leaves', () => {
    point(null, 'name')
    wait(PORTRAIT_REST - 1)
    expect(shown()).toEqual([])
    wait(1)
    expect(shown()).toEqual(['card nancy'])
    point('name', null)
    wait(200)
    expect(shown()).toEqual([])
})

test('passing over a face shows nothing', () => {
    point(null, 'name')
    wait(100)
    point('name', null)
    wait(1000)
    expect(shown()).toEqual([])
})

test('a tile and the face in it are one, and answer sooner', () => {
    point(null, 'tile')
    wait(PORTRAIT_REST_TILE / 2)
    point('tile', 'face')
    wait(PORTRAIT_REST_TILE / 2)
    expect(shown()).toEqual(['card oz'])
    expect(document.getElementById('tile')!.hasAttribute('aria-describedby')).toBe(true)
})

test('the next face swaps the card at once, and only one shows', () => {
    point(null, 'name')
    wait(PORTRAIT_REST)
    point('name', 'face')
    expect(shown()).toEqual(['card oz'])
    wait(1000)
    expect(shown()).toEqual(['card oz'])
})

test('Escape, a press and a scroll of its own list put it away until the pointer comes back', () => {
    const open = () => {
        point('name', null)
        wait(200)
        point(null, 'name')
        wait(PORTRAIT_REST)
        expect(shown()).toEqual(['card nancy'])
    }
    open()
    act(() => void window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })))
    expect(shown()).toEqual([])
    open()
    act(() => void document.getElementById('name')!.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })))
    wait(1000)
    expect(shown()).toEqual([])
    open()
    const other = document.body.appendChild(document.createElement('div'))
    act(() => void other.dispatchEvent(new Event('scroll')))
    expect(shown()).toEqual(['card nancy'])
    other.remove()
    act(() => void document.getElementById('list')!.dispatchEvent(new Event('scroll')))
    expect(shown()).toEqual([])
})

test('touch, an agent the person cannot see and a face being chosen show nothing', () => {
    point(null, 'name', 'touch')
    wait(1000)
    expect(shown()).toEqual([])
    point(null, 'stranger')
    wait(1000)
    expect(shown()).toEqual([])
    act(() => root.render(faces(true)))
    point('stranger', 'chosen')
    wait(1000)
    expect(shown()).toEqual([])
})
