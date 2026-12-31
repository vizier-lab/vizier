// @vitest-environment happy-dom
import { MotionGlobalConfig } from 'motion/react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, test } from 'vitest'
import { FileStrip, type StripFile } from './FileStrip'

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
// One still running when its test ends is reported as an error.
MotionGlobalConfig.skipAnimations = true

let root: Root
let host: HTMLElement
const picture = (key: string): StripFile => ({ key, name: `${key}.png`, path: null, src: `https://example.test/${key}.png` })
const draw = (files: StripFile[], drawing: number) => act(() => root.render(<FileStrip files={files} drawing={drawing} agentId="oz" />))
const places = () => host.querySelectorAll('[role=status]').length
/** Pictures that showed through the dots. */
const arrived = () => [...host.querySelectorAll('.animate-picture-arrive')].map((n) => n.getAttribute('src'))

beforeEach(() => {
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
})

test('a picture being drawn has a place before any file is saved, and the finished one takes it', () => {
    draw([], 1)
    expect(places()).toBe(1)
    draw([picture('a')], 0)
    expect(places()).toBe(0)
    expect(arrived()).toEqual(['https://example.test/a.png'])
})

test('only what arrives while one is drawn shows through the dots', () => {
    draw([picture('old')], 0)
    draw([picture('old')], 1)
    draw([picture('old'), picture('new')], 0)
    draw([picture('old'), picture('new'), picture('later')], 0)
    expect(arrived()).toEqual(['https://example.test/new.png'])
})

test('one being drawn goes before the files already there', () => {
    draw([picture('old')], 1)
    expect(host.textContent).toMatch(/^Drawing a picture.*old\.png/)
})

test('nothing to show draws nothing', () => {
    draw([], 0)
    expect(host.innerHTML).toBe('')
})
