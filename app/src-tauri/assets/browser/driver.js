// The page driver of the desktop browser. It runs in every page of an agent's browser before
// the page's own scripts, and the app calls it with `eval`.
//
// The page is someone else's: built-ins are captured here, before it can replace them, and
// loops are used instead of array methods. Results go back through the webview's own
// serialization, never through the page's `JSON`.
;(() => {
    'use strict'
    if (window.top !== window) return

    const NAME = '__VZ_DRIVER__'
    const win = window
    const doc = document
    const apply = Reflect.apply
    const define = Object.defineProperty
    const freeze = Object.freeze
    const descriptor = Object.getOwnPropertyDescriptor
    const random = Math.random
    const round = Math.round
    const lower = String.prototype.toLowerCase
    const slice = String.prototype.slice
    const trim = String.prototype.trim
    const replace = String.prototype.replace
    const split = String.prototype.split
    const indexOf = String.prototype.indexOf
    const Weak = win.WeakMap
    const weakGet = Weak.prototype.get
    const weakSet = Weak.prototype.set
    const Strong = win.Map
    const mapGet = Strong.prototype.get
    const mapSet = Strong.prototype.set
    const getStyle = win.getComputedStyle
    const Observer = win.MutationObserver
    const EventType = win.Event
    const MouseType = win.MouseEvent
    const PointerType = win.PointerEvent || win.MouseEvent
    const KeyType = win.KeyboardEvent
    const InputType = win.InputEvent || win.Event

    const text = (value, limit) => {
        let s = value == null ? '' : '' + value
        s = apply(trim, apply(replace, s, [/\s+/g, ' ']), [])
        return limit && s.length > limit ? apply(slice, s, [0, limit - 1]) + '…' : s
    }
    const low = (value) => apply(lower, '' + (value == null ? '' : value), [])
    const attr = (el, name) => (el.getAttribute ? el.getAttribute(name) : null)
    const tagOf = (el) => low(el.tagName || '')
    const fail = (code, message) => {
        throw new Error(code + ': ' + message)
    }

    let mutations = 0
    const bump = () => {
        mutations += 1
    }
    const docId = apply(slice, '' + random(), [2, 12])
    if (Observer) new Observer(bump).observe(doc, { subtree: true, childList: true, attributes: true, characterData: true })
    doc.addEventListener('input', bump, true)
    doc.addEventListener('change', bump, true)

    /** Refs of the latest read only: `ref` -> element and element -> `ref`. */
    let byRef = new Strong()
    let refOf = new Weak()

    const INTERACTIVE_ROLES = ' button link checkbox radio tab menuitem menuitemcheckbox menuitemradio option switch combobox textbox searchbox slider spinbutton '

    const interactive = (el) => {
        const tag = tagOf(el)
        if (tag === 'a') return attr(el, 'href') != null
        if (tag === 'button' || tag === 'select' || tag === 'textarea' || tag === 'summary') return true
        if (tag === 'input') return low(attr(el, 'type')) !== 'hidden'
        const role = attr(el, 'role')
        if (role && apply(indexOf, INTERACTIVE_ROLES, [' ' + low(role) + ' ']) >= 0) return true
        const editable = attr(el, 'contenteditable')
        if (editable === '' || editable === 'true') return true
        if (attr(el, 'onclick') != null) return true
        const tabindex = attr(el, 'tabindex')
        return tabindex != null && tabindex !== '-1'
    }

    const visible = (el) => {
        if (!el.getBoundingClientRect) return false
        const style = getStyle(el)
        if (style.display === 'none' || style.visibility === 'hidden' || style.opacity === '0') return false
        const box = el.getBoundingClientRect()
        return box.width > 0 && box.height > 0
    }

    const roleOf = (el) => {
        const role = attr(el, 'role')
        if (role) return low(role)
        const tag = tagOf(el)
        if (tag === 'a') return 'link'
        if (tag === 'select') return 'combobox'
        if (tag === 'textarea') return 'textbox'
        if (tag === 'input') {
            const type = low(attr(el, 'type') || 'text')
            if (type === 'submit' || type === 'button' || type === 'reset' || type === 'image') return 'button'
            if (type === 'checkbox' || type === 'radio') return type
            if (type === 'password') return 'password'
            if (type === 'file') return 'file'
            return 'textbox'
        }
        if (tag === 'button' || tag === 'summary') return 'button'
        const editable = attr(el, 'contenteditable')
        return editable === '' || editable === 'true' ? 'textbox' : tag
    }

    const nameOf = (el) => {
        const label = attr(el, 'aria-label')
        if (label) return text(label, 100)
        const by = attr(el, 'aria-labelledby')
        if (by) {
            const ids = apply(split, by, [' '])
            let joined = ''
            for (let i = 0; i < ids.length; i++) {
                const other = ids[i] && doc.getElementById(ids[i])
                if (other) joined += ' ' + other.textContent
            }
            if (text(joined)) return text(joined, 100)
        }
        if (el.labels && el.labels.length) return text(el.labels[0].textContent, 100)
        const tag = tagOf(el)
        if (tag === 'input') {
            const type = low(attr(el, 'type'))
            if ((type === 'submit' || type === 'button' || type === 'reset') && el.value) return text(el.value, 100)
        }
        if (tag !== 'input' && tag !== 'select' && tag !== 'textarea') {
            const inner = text(el.innerText || el.textContent, 100)
            if (inner) return inner
            const picture = el.querySelector && el.querySelector('img[alt]')
            if (picture) return text(attr(picture, 'alt'), 100)
        }
        return text(attr(el, 'placeholder') || attr(el, 'title') || attr(el, 'alt') || attr(el, 'name'), 100)
    }

    /** Every element under `root`, open shadow roots included, in document order. */
    const walk = (root, visit) => {
        const all = root.querySelectorAll('*')
        for (let i = 0; i < all.length; i++) {
            visit(all[i])
            if (all[i].shadowRoot) walk(all[i].shadowRoot, visit)
        }
    }

    const MAX_ELEMENTS = 400

    /** The page as text and the elements that can be acted on, numbered from `from`. */
    const snapshot = (options) => {
        const within = options.within ? find(options.within) : null
        const root = within || doc.body || doc.documentElement
        byRef = new Strong()
        refOf = new Weak()
        let next = options.from || 1
        let truncated = false
        const elements = []
        const describe = (el) => {
            if (!interactive(el) || !visible(el)) return
            if (elements.length >= MAX_ELEMENTS) {
                truncated = true
                return
            }
            const ref = 'ref_' + next++
            apply(mapSet, byRef, [ref, el])
            apply(weakSet, refOf, [el, ref])
            const role = roleOf(el)
            const entry = { ref: ref, role: role, name: nameOf(el) }
            const tag = tagOf(el)
            if (role === 'checkbox' || role === 'radio' || role === 'switch') entry.checked = !!(el.checked || attr(el, 'aria-checked') === 'true')
            else if (!secret(el) && (tag === 'input' || tag === 'textarea' || tag === 'select') && role !== 'button') entry.value = text(el.value, 200)
            if (tag === 'select') {
                const options_ = []
                for (let i = 0; i < el.options.length && i < 50; i++) options_[options_.length] = text(el.options[i].text, 60)
                entry.options = options_
            }
            if (el.required) entry.required = true
            if (el.disabled) entry.disabled = true
            if (tag === 'a') entry.href = text(attr(el, 'href'), 200)
            elements[elements.length] = entry
        }
        if (root) {
            if (within) describe(root)
            walk(root, describe)
        }
        const result = { elements: elements, next: next, truncated: truncated }
        if (options.text !== false) {
            let content = root ? '' + (root.innerText != null ? root.innerText : root.textContent) : ''
            content = apply(trim, apply(replace, content, [/\n{3,}/g, '\n\n']), [])
            const limit = options.maxChars || 20000
            if (content.length > limit) {
                content = apply(slice, content, [0, limit])
                result.truncated = true
            }
            result.page_content = content
        }
        return result
    }

    const find = (ref) => {
        const el = apply(mapGet, byRef, [ref])
        if (!el || !el.isConnected) fail('stale_ref', ref + ' is from an older read; read the page again')
        return el
    }

    /** The element an action is about: by ref, or by a point in the visible page. */
    const target = (args) => {
        if (args.ref) return find(args.ref)
        if (typeof args.x !== 'number' || typeof args.y !== 'number') return null
        let el = doc.elementFromPoint(args.x, args.y)
        while (el && el.shadowRoot) {
            const inner = el.shadowRoot.elementFromPoint(args.x, args.y)
            if (!inner || inner === el) break
            el = inner
        }
        if (!el) fail('no_element', 'nothing is at ' + args.x + ',' + args.y)
        if (tagOf(el) === 'iframe') fail('unsupported', 'that point is inside a frame, which cannot be reached')
        return el
    }

    const rect = (el) => {
        const box = el.getBoundingClientRect()
        return { x: round(box.left), y: round(box.top), w: round(box.width), h: round(box.height) }
    }

    const show = (el) => {
        if (el.scrollIntoView) el.scrollIntoView({ block: 'center', inline: 'center' })
    }

    const mouse = (el, types) => {
        const box = el.getBoundingClientRect()
        const at = { bubbles: true, cancelable: true, composed: true, view: win, clientX: box.left + box.width / 2, clientY: box.top + box.height / 2, button: 0 }
        for (let i = 0; i < types.length; i++) {
            const Type = apply(indexOf, types[i], ['pointer']) === 0 ? PointerType : MouseType
            el.dispatchEvent(new Type(types[i], at))
        }
    }

    const click = (el) => {
        mouse(el, ['pointerover', 'mouseover', 'pointerdown', 'mousedown'])
        if (el.focus) el.focus()
        mouse(el, ['pointerup', 'mouseup'])
        if (el.click) el.click()
        else mouse(el, ['click'])
    }

    /** Whether the element takes a password: the agent never types or reads one. */
    const secret = (el) => {
        if (tagOf(el) !== 'input') return false
        const autocomplete = low(attr(el, 'autocomplete'))
        return low(el.type) === 'password' || apply(indexOf, autocomplete, ['current-password']) >= 0 || apply(indexOf, autocomplete, ['new-password']) >= 0
    }

    const editableText = (el) => {
        const tag = tagOf(el)
        if (tag === 'textarea') return true
        if (tag !== 'input') return false
        return apply(indexOf, ' checkbox radio button submit reset file image range color ', [' ' + low(el.type) + ' ']) < 0
    }
    const contentEditable = (el) => {
        const editable = attr(el, 'contenteditable')
        return el.isContentEditable === true || editable === '' || editable === 'true'
    }

    /** The field `type` goes into: the element, the control of a label, or a field inside it. */
    const field = (el) => {
        if (editableText(el) || contentEditable(el)) return el
        if (tagOf(el) === 'label' && el.control) return el.control
        const inner = el.querySelector && el.querySelector('input, textarea, [contenteditable=""], [contenteditable="true"]')
        if (inner) return inner
        return fail('no_element', 'that element does not take text')
    }

    /** Set a form control's value the way typing does, so frameworks that track it notice. */
    const setValue = (el, value) => {
        const tag = tagOf(el)
        const proto = tag === 'textarea' ? win.HTMLTextAreaElement : tag === 'select' ? win.HTMLSelectElement : win.HTMLInputElement
        const own = proto && descriptor(proto.prototype, 'value')
        if (own && own.set) apply(own.set, el, [value])
        else el.value = value
    }
    const changed = (el, data) => {
        el.dispatchEvent(new InputType('input', { bubbles: true, composed: true, inputType: 'insertText', data: data }))
        el.dispatchEvent(new EventType('change', { bubbles: true }))
    }

    const press = (el, combo) => {
        const parts = apply(split, '' + combo, ['+'])
        const key = parts[parts.length - 1] || '+'
        const held = {}
        for (let i = 0; i < parts.length - 1; i++) held[low(parts[i])] = true
        const init = {
            key: key === 'Space' ? ' ' : key,
            bubbles: true,
            cancelable: true,
            composed: true,
            ctrlKey: !!(held.control || held.ctrl),
            shiftKey: !!held.shift,
            altKey: !!held.alt,
            metaKey: !!(held.meta || held.cmd),
        }
        const go = el.dispatchEvent(new KeyType('keydown', init))
        if (go) {
            const tag = tagOf(el)
            if (key === 'Enter') {
                if (tag === 'button' || tag === 'a') el.click()
                else if (tag === 'input' && el.form) el.form.requestSubmit()
            } else if (key === 'Space' && (tag === 'button' || roleOf(el) === 'checkbox')) el.click()
            else if (low(key) === 'a' && (init.ctrlKey || init.metaKey) && el.select) el.select()
        }
        el.dispatchEvent(new KeyType('keyup', init))
    }

    const choose = (el, wanted) => {
        if (tagOf(el) !== 'select') fail('no_element', 'that element is not a list of options')
        const want = low(text(wanted))
        const labels = []
        for (let i = 0; i < el.options.length; i++) {
            const option = el.options[i]
            if (low(text(option.text)) === want || low(option.value) === want) {
                setValue(el, option.value)
                changed(el, null)
                return
            }
            labels[labels.length] = text(option.text, 40)
        }
        let list = ''
        for (let i = 0; i < labels.length && i < 20; i++) list += (i ? ', ' : '') + labels[i]
        fail('no_element', 'no option "' + wanted + '"; the options are ' + list)
    }

    /** Do one action. Answers where it happened and whether a field's value changed. */
    const act = (args) => {
        const action = args.action
        let el = target(args)
        if (action === 'scroll') {
            const dx = args.dx || 0
            const dy = args.dy || 0
            if (!dx && !dy) {
                if (!el) fail('no_element', 'scroll needs dx or dy, or a ref to bring into view')
                show(el)
            } else if (el && el.scrollHeight > el.clientHeight + 1) el.scrollBy(dx, dy)
            else win.scrollBy(dx, dy)
            bump()
            return { target: el ? rect(el) : null, name: el ? nameOf(el) : '', changed: true }
        }
        if (action === 'key') {
            if (!args.key) fail('no_element', 'key needs a key')
            el = el || doc.activeElement || doc.body
            press(el, args.key)
            return { target: el === doc.body ? null : rect(el), name: nameOf(el), changed: false }
        }
        if (!el) fail('no_element', action + ' needs a ref, or x and y')
        if (el.disabled) fail('no_element', 'that element is disabled')
        show(el)
        if (action === 'click') {
            const at = rect(el)
            const name = nameOf(el)
            click(el)
            return { target: at, name: name, changed: false }
        }
        if (action === 'hover') {
            mouse(el, ['pointerover', 'mouseover', 'pointerenter', 'mouseenter', 'pointermove', 'mousemove'])
            return { target: rect(el), name: nameOf(el), changed: false }
        }
        if (action === 'select') {
            const before = el.value
            choose(el, args.text)
            return { target: rect(el), name: nameOf(el), changed: before !== el.value }
        }
        if (action === 'type') {
            const into = field(el)
            if (secret(into)) fail('refused', 'password fields are typed by the person; use browser_ask_person')
            if (into.disabled || into.readOnly) fail('no_element', 'that field cannot be edited')
            const words = '' + (args.text == null ? '' : args.text)
            if (into.focus) into.focus()
            let before
            let after
            if (editableText(into)) {
                before = into.value
                setValue(into, args.clear === false ? into.value + words : words)
                changed(into, words)
                after = into.value
            } else {
                before = into.textContent
                const range = doc.createRange()
                range.selectNodeContents(into)
                if (args.clear === false) range.collapse(false)
                const selection = win.getSelection()
                selection.removeAllRanges()
                selection.addRange(range)
                if (!(doc.execCommand && doc.execCommand('insertText', false, words))) {
                    into.textContent = args.clear === false ? before + words : words
                    changed(into, words)
                }
                after = into.textContent
            }
            if (args.submit) press(into, 'Enter')
            return { target: rect(into), name: nameOf(into), changed: before !== after }
        }
        return fail('unsupported', 'there is no action called ' + action)
    }

    const state = () => ({
        url: '' + win.location.href,
        title: text(doc.title, 300),
        ready: doc.readyState,
        doc: docId,
        mutations: mutations,
        x: round(win.scrollX || 0),
        y: round(win.scrollY || 0),
        w: win.innerWidth,
        h: win.innerHeight,
    })

    /** Whether what a wait is for is on the page. */
    const has = (wanted) => {
        if (wanted.text != null) {
            const content = doc.body ? doc.body.innerText || doc.body.textContent : ''
            return apply(indexOf, low(content), [low(wanted.text)]) >= 0
        }
        const selector = '' + wanted.element
        if (apply(indexOf, selector, ['ref_']) === 0) {
            const el = apply(mapGet, byRef, [selector])
            return !!el && el.isConnected && visible(el)
        }
        let el
        try {
            el = doc.querySelector(selector)
        } catch (e) {
            fail('no_element', '"' + selector + '" is not a ref or a CSS selector')
        }
        return !!el && visible(el)
    }

    define(win, NAME, { value: freeze({ snapshot: snapshot, act: act, state: state, has: has }), enumerable: false, writable: false, configurable: false })
})()
