// @vitest-environment happy-dom
/**
 * The desktop browser's page driver. The app injects it into an agent's pages; here it runs in
 * a DOM without layout, so every element is given a size.
 */
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { beforeAll, beforeEach, describe, expect, it } from 'vitest'

type Entry = { ref: string; role: string; name: string; value?: string; checked?: boolean; required?: boolean; href?: string }
type Driver = {
    snapshot(options: { text?: boolean; maxChars?: number; within?: string; from?: number }): { page_content?: string; elements: Entry[]; next: number; truncated: boolean }
    act(args: Record<string, unknown>): { name: string; changed: boolean }
    state(): { url: string; title: string; doc: string; mutations: number }
    has(wanted: { text?: string; element?: string }): boolean
}

let driver: Driver

beforeAll(() => {
    window.HTMLElement.prototype.getBoundingClientRect = () => ({ x: 0, y: 0, left: 0, top: 0, right: 100, bottom: 20, width: 100, height: 20, toJSON: () => ({}) }) as DOMRect
    const path = resolve(__dirname, '../../../../app/src-tauri/assets/browser/driver.js')
    new Function(readFileSync(path, 'utf8'))()
    driver = (window as unknown as Record<string, Driver>).__VZ_DRIVER__
})

beforeEach(() => {
    document.body.innerHTML = `
        <h1>Where to next?</h1>
        <form id="search">
            <label for="to">To</label><input id="to" required>
            <input id="pass" type="password" value="hunter2" aria-label="Password">
            <input id="new" autocomplete="new-password" aria-label="New one">
            <select aria-label="Class"><option value="e">Economy</option><option value="b">Business</option></select>
            <input type="checkbox" aria-label="Direct only">
            <button>Search</button>
        </form>
        <a href="/f/118">07:10 · $118</a>
        <div role="button" tabindex="0">More</div>
        <div contenteditable="true" aria-label="Note"></div>
        <span style="display:none"><button>Hidden</button></span>
    `
})

const read = (from = 1) => driver.snapshot({ from })
const entry = (name: string, elements = read().elements) => {
    const found = elements.find((e) => e.name === name)
    if (!found) throw new Error(`no element called ${name}: ${elements.map((e) => e.name).join(', ')}`)
    return found
}

describe('snapshot', () => {
    it('lists what can be acted on, with a role and a name', () => {
        const { elements, page_content } = read()
        expect(elements.map((e) => [e.role, e.name])).toEqual(
            expect.arrayContaining([
                ['textbox', 'To'],
                ['password', 'Password'],
                ['combobox', 'Class'],
                ['checkbox', 'Direct only'],
                ['button', 'Search'],
                ['link', '07:10 · $118'],
                ['button', 'More'],
                ['textbox', 'Note'],
            ]),
        )
        expect(entry('To', elements)).toMatchObject({ value: '', required: true })
        expect(entry('07:10 · $118', elements).href).toBe('/f/118')
        expect(page_content).toContain('Where to next?')
    })

    it('never reports what is in a password field', () => {
        expect(entry('Password').value).toBeUndefined()
    })

    it('numbers refs from where the last read stopped, and drops the older ones', () => {
        const first = read()
        const second = read(first.next)
        expect(second.elements[0].ref).toBe(`ref_${first.next}`)
        expect(() => driver.act({ action: 'click', ref: first.elements[0].ref })).toThrow(/^stale_ref:/)
    })

    it('cuts long text and says so', () => {
        expect(driver.snapshot({ maxChars: 5 })).toMatchObject({ page_content: 'Where', truncated: true })
    })
})

describe('act', () => {
    it('types the way a person does, so a controlled input notices', () => {
        const input = document.querySelector<HTMLInputElement>('#to')!
        const seen: string[] = []
        input.addEventListener('input', () => seen.push(input.value))
        input.addEventListener('change', () => seen.push('change'))
        const done = driver.act({ action: 'type', ref: entry('To').ref, text: 'Singapore' })
        expect(done).toMatchObject({ name: 'To', changed: true })
        expect(input.value).toBe('Singapore')
        expect(seen).toEqual(['Singapore', 'change'])
        driver.act({ action: 'type', ref: entry('To').ref, text: ' SIN', clear: false })
        expect(input.value).toBe('Singapore SIN')
    })

    it('refuses a password field, however it is marked', () => {
        for (const name of ['Password', 'New one']) {
            expect(() => driver.act({ action: 'type', ref: entry(name).ref, text: 'x' })).toThrow(/^refused: password fields/)
        }
        expect(document.querySelector<HTMLInputElement>('#pass')!.value).toBe('hunter2')
    })

    it('submits the form on Enter', () => {
        let submitted = 0
        document.querySelector('#search')!.addEventListener('submit', (e) => {
            e.preventDefault()
            submitted += 1
        })
        document.querySelector<HTMLInputElement>('#to')!.value = 'x'
        driver.act({ action: 'type', ref: entry('To').ref, text: 'Singapore', submit: true })
        expect(submitted).toBe(1)
    })

    it('chooses an option by its label, and names the options when there is none', () => {
        driver.act({ action: 'select', ref: entry('Class').ref, text: 'business' })
        expect(document.querySelector('select')!.value).toBe('b')
        expect(() => driver.act({ action: 'select', ref: entry('Class').ref, text: 'First' })).toThrow(/Economy, Business/)
    })

    it('clicks', () => {
        let clicks = 0
        document.querySelector('[role=button]')!.addEventListener('click', () => (clicks += 1))
        driver.act({ action: 'click', ref: entry('More').ref })
        expect(clicks).toBe(1)
    })

    it('says so when there is nothing to act on', () => {
        expect(() => driver.act({ action: 'click' })).toThrow(/^no_element:/)
        expect(() => driver.act({ action: 'dance', ref: entry('Search').ref })).toThrow(/^unsupported:/)
    })
})

describe('what changed and what a wait looks for', () => {
    it('counts what changes on the page', async () => {
        const before = driver.state().mutations
        document.body.appendChild(document.createElement('p'))
        await new Promise((resolve) => setTimeout(resolve, 10))
        expect(driver.state().mutations).toBeGreaterThan(before)
    })

    it('finds text and elements', () => {
        expect(driver.has({ text: 'where to' })).toBe(true)
        expect(driver.has({ text: 'nothing like this' })).toBe(false)
        expect(driver.has({ element: '#to' })).toBe(true)
        expect(driver.has({ element: '#absent' })).toBe(false)
        expect(() => driver.has({ element: '::' })).toThrow(/^no_element:/)
    })

    it('keeps working after the page replaces built-ins', () => {
        const stringify = JSON.stringify
        const map = Array.prototype.map
        try {
            JSON.stringify = () => 'tampered'
            Array.prototype.map = () => ['tampered'] as never
            expect(driver.snapshot({}).elements.length).toBeGreaterThan(5)
        } finally {
            JSON.stringify = stringify
            Array.prototype.map = map
        }
    })
})
