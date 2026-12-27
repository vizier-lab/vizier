import { useEffect } from 'react'
import { offerOf } from '../../stores/actions'
import { useOmnisearch } from '../../stores/omnisearch'
import { actionFor, useShortcuts } from '../../stores/shortcuts'
import { somethingOpen } from '../overlay'
import { actionOf } from './actions'
import { comboOf } from './keys'

const isField = (el: EventTarget | null) => el instanceof HTMLElement && (el.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName))

/** A box of text has no use of its own for Escape, where a search field clears itself with it. */
const isTextBox = (el: EventTarget | null) => el instanceof HTMLTextAreaElement || (el instanceof HTMLElement && el.matches('[data-message-field]'))

/** The app's one listener for shortcuts. Keys that do nothing here are left to the browser. */
export function useShortcutKeys() {
    useEffect(() => {
        // Seen on the way down, while what Escape is meant for is still open.
        let closes = false
        const before = (e: KeyboardEvent) => {
            closes = e.key === 'Escape' && (somethingOpen() || (isField(e.target) && !isTextBox(e.target)))
        }
        const on = (e: KeyboardEvent) => {
            // Already used: a rich text editor keeps Ctrl B for bold.
            if (e.defaultPrevented || e.isComposing || closes) return
            const keys = comboOf(e)
            const id = keys && actionFor(keys, useShortcuts.getState().changed)
            if (!id) return
            const { steps } = actionOf(id)
            if (steps && isField(e.target)) return
            // An open dialog keeps the keys, except that search's own shut it again.
            if (document.querySelector('dialog:modal') && !(id === 'search' && useOmnisearch.getState().open)) return
            const offer = offerOf(id)
            if (!offer) return
            e.preventDefault()
            if (!e.repeat || steps) offer.run()
        }
        window.addEventListener('keydown', before, true)
        window.addEventListener('keydown', on)
        return () => {
            window.removeEventListener('keydown', before, true)
            window.removeEventListener('keydown', on)
        }
    }, [])
}
