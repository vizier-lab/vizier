// Drives the page from inside its own frame, for a test run: outline it with refs, then click,
// type, press and scroll by ref. It can reach nothing outside the document it runs in.
//
// Events made by script are not trusted input: hover styles, native drag and drop and file
// pickers do not respond to them.

export type OutlineNode = { ref?: string; tag: string; role?: string; name?: string; value?: string; disabled?: boolean }

const INTERACTIVE = 'a[href],button,input,select,textarea,summary,[role="button"],[role="tab"],[role="switch"],[role="checkbox"],[role="option"],[role="menuitem"],[onclick],[contenteditable="true"],[tabindex]:not([tabindex="-1"])'
const SKIP = new Set(['SCRIPT', 'STYLE', 'TEMPLATE', 'NOSCRIPT'])
const MAX_NODES = 500
const MAX_NAME = 120
const RING_MS = 350
const POLL_MS = 100
const QUIET_MS = 500

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))

const clip = (text: string) => {
    const flat = text.replace(/\s+/g, ' ').trim()
    return flat.length > MAX_NAME ? `${flat.slice(0, MAX_NAME)}…` : flat
}

function hidden(el: Element): boolean {
    if ((el as HTMLElement).hidden || el.getAttribute('aria-hidden') === 'true') return true
    const style = getComputedStyle(el)
    return style.display === 'none' || style.visibility === 'hidden'
}

function nameOf(el: Element): string {
    const labelled = el.getAttribute('aria-label')
    if (labelled) return clip(labelled)
    const labels = (el as HTMLInputElement).labels
    if (labels?.length) return clip(labels[0].textContent ?? '')
    const own = el.textContent?.trim() ? el.textContent : (el.getAttribute('placeholder') ?? el.getAttribute('alt') ?? el.getAttribute('title') ?? el.getAttribute('name') ?? '')
    return clip(own ?? '')
}

export type Driver = ReturnType<typeof makeDriver>

export function makeDriver(root: Document = document) {
    const refs = new Map<string, Element>()
    let next = 1

    const refOf = (el: Element) => {
        for (const [ref, known] of refs) if (known === el) return ref
        const ref = `e${next++}`
        refs.set(ref, el)
        return ref
    }

    const find = (ref: string): HTMLElement => {
        const el = refs.get(ref)
        if (!el?.isConnected) throw new Error(`${ref} is from an older read; read the page again`)
        return el as HTMLElement
    }

    const outline = (): { nodes: OutlineNode[]; truncated: boolean } => {
        const nodes: OutlineNode[] = []
        let truncated = false
        const walk = (el: Element) => {
            if (truncated || SKIP.has(el.tagName) || hidden(el)) return
            if (nodes.length >= MAX_NODES) {
                truncated = true
                return
            }
            const tag = el.tagName.toLowerCase()
            if (el.matches(INTERACTIVE)) {
                const input = el as HTMLInputElement
                const toggle = input.type === 'checkbox' || input.type === 'radio'
                const value = toggle ? String(input.checked) : 'value' in input && tag !== 'button' ? clip(String(input.value)) : undefined
                nodes.push({
                    ref: refOf(el),
                    tag,
                    role: el.getAttribute('role') ?? (tag === 'input' ? input.type : undefined),
                    name: nameOf(el),
                    value,
                    disabled: input.disabled === true || undefined,
                })
                return
            }
            const text = clip([...el.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent).join(' '))
            if (text) nodes.push({ tag, name: text })
            for (const child of el.children) walk(child)
        }
        if (root.body) walk(root.body)
        return { nodes, truncated }
    }

    const pointer = (el: HTMLElement, type: string) => {
        const box = el.getBoundingClientRect()
        const init = { bubbles: true, cancelable: true, composed: true, button: 0, clientX: box.x + box.width / 2, clientY: box.y + box.height / 2 }
        const Kind = type.startsWith('pointer') && typeof PointerEvent === 'function' ? PointerEvent : MouseEvent
        el.dispatchEvent(new Kind(type, init))
    }

    const click = (ref: string) => {
        const el = find(ref)
        if ((el as HTMLButtonElement).disabled) throw new Error(`${ref} is disabled`)
        el.scrollIntoView?.({ block: 'center' })
        pointer(el, 'pointerdown')
        pointer(el, 'mousedown')
        el.focus()
        pointer(el, 'pointerup')
        pointer(el, 'mouseup')
        el.click()
    }

    /** Set a value the way React and plain listeners both see it. */
    const type = (ref: string, text: string) => {
        const el = find(ref)
        el.focus()
        if (el.isContentEditable) {
            el.textContent = text
        } else {
            const field = el as HTMLInputElement
            if (!('value' in field) || field.disabled || field.readOnly) throw new Error(`${ref} cannot be typed into`)
            const setter = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(field), 'value')?.set
            if (setter) setter.call(field, text)
            else field.value = text
        }
        el.dispatchEvent(new Event('input', { bubbles: true }))
        el.dispatchEvent(new Event('change', { bubbles: true }))
    }

    const press = (key: string, ref?: string) => {
        const el = ref ? find(ref) : ((root.activeElement as HTMLElement | null) ?? root.body)
        const init = { key, bubbles: true, cancelable: true, composed: true }
        const allowed = el.dispatchEvent(new KeyboardEvent('keydown', init))
        el.dispatchEvent(new KeyboardEvent('keyup', init))
        // The keyboard defaults a page relies on do not happen for a made event.
        if (!allowed) return
        if (key === 'Enter' && el instanceof HTMLInputElement) el.form?.requestSubmit()
        else if ((key === 'Enter' || key === ' ') && el.matches('button,a[href],[role="button"]')) el.click()
    }

    const scroll = (direction: 'up' | 'down' | 'left' | 'right', ref?: string) => {
        const el = ref ? find(ref) : (root.scrollingElement ?? root.documentElement)
        const by = Math.round((el.clientHeight || 400) * 0.8)
        const sign = direction === 'up' || direction === 'left' ? -1 : 1
        el.scrollBy(direction === 'left' || direction === 'right' ? { left: sign * by } : { top: sign * by })
    }

    /** Ring what is about to be acted on, so the person can follow. */
    const point = async (ref: string) => {
        const el = find(ref)
        el.scrollIntoView?.({ block: 'nearest' })
        const before = el.style.outline
        el.style.outline = '2px solid var(--vz-live)'
        await sleep(RING_MS)
        el.style.outline = before
    }

    const act = async (args: Record<string, unknown>) => {
        const ref = typeof args.ref === 'string' ? args.ref : undefined
        const text = typeof args.text === 'string' ? args.text : ''
        const need = () => {
            if (!ref) throw new Error(`${args.action} needs a ref`)
            return ref
        }
        if (ref) await point(ref)
        switch (args.action) {
            case 'click':
                click(need())
                break
            case 'type':
            case 'select':
                type(need(), text)
                if (args.submit === true) press('Enter', ref)
                break
            case 'key':
                if (typeof args.key !== 'string') throw new Error('key needs a key')
                press(args.key, ref)
                break
            case 'scroll':
                scroll((args.direction as 'up' | 'down' | 'left' | 'right') ?? 'down', ref)
                break
            default:
                throw new Error(`there is no action ${args.action}`)
        }
        return { done: true }
    }

    const wait = async (args: Record<string, unknown>) => {
        const limit = Math.min(Math.max(Number(args.timeout_ms) || 10_000, 1_000), 20_000)
        const start = Date.now()
        const seen = () => root.body?.textContent ?? ''
        let last = root.body?.innerHTML ?? ''
        let still = Date.now()
        while (Date.now() - start < limit) {
            if (args.for === 'text') {
                if (seen().includes(String(args.value ?? ''))) return { found: true }
            } else {
                const now = root.body?.innerHTML ?? ''
                if (now !== last) [last, still] = [now, Date.now()]
                else if (Date.now() - still >= QUIET_MS) return { settled: true }
            }
            await sleep(POLL_MS)
        }
        return { timed_out: true }
    }

    /** One message of the host: `read`, `act` or `wait`. */
    const perform = async (action: string, args: Record<string, unknown>) => {
        if (action === 'read') return outline()
        if (action === 'act') return act(args)
        if (action === 'wait') return wait(args)
        throw new Error(`there is no ${action}`)
    }

    return { outline, click, type, press, scroll, perform }
}
