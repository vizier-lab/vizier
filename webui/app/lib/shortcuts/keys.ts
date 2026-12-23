// Keys are written as one string, "mod+shift+o": the modifiers in a fixed order, then one key.
// `mod` is Ctrl, or ⌘ on a Mac, so the same string means the usual keys on both.

export const isMac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent)

const MODIFIERS = ['mod', 'ctrl', 'win', 'alt', 'shift'] as const
type Modifier = (typeof MODIFIERS)[number]

type KeyPress = Pick<KeyboardEvent, 'key' | 'code' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey'> & { getModifierState?: (key: string) => boolean }

const isModifierKey = (key: string) => ['Control', 'Shift', 'Alt', 'Meta', 'AltGraph', 'OS'].includes(key)

/** AltGr types characters, and Windows reports it as Ctrl and Alt held together. */
const typesWithAltGr = (e: KeyPress) => !!e.getModifierState?.('AltGraph')

/** The modifiers held, as a combo without a key. */
export function heldOf(e: KeyPress, mac = isMac): string {
    const held: Record<Modifier, boolean> = {
        mod: mac ? e.metaKey : e.ctrlKey,
        ctrl: mac && e.ctrlKey,
        win: !mac && e.metaKey,
        alt: e.altKey,
        shift: e.shiftKey,
    }
    return typesWithAltGr(e) ? '' : MODIFIERS.filter((m) => held[m]).join('+')
}

/** The keys pressed, or null while only modifiers are held. */
export function comboOf(e: KeyPress, mac = isMac): string | null {
    if (!e.key || isModifierKey(e.key)) return null
    let key = e.key === ' ' ? 'space' : e.key === '+' ? 'plus' : e.key.toLowerCase()
    // By the character typed, so the keys follow the layout. Not where a modifier types another
    // character than the one on the key, nor in an alphabet the shortcuts aren't written in.
    const onKey = /^(Key|Digit)(.)$/.exec(e.code ?? '')
    if (onKey && ((mac && e.altKey) || (e.shiftKey && onKey[1] === 'Digit') || (key.length === 1 && key > '\x7f') || key === 'dead')) key = onKey[2].toLowerCase()
    const held = heldOf(e, mac)
    return held ? `${held}+${key}` : key
}

const NAMES: Record<string, string> = {
    escape: 'Esc',
    arrowup: '↑',
    arrowdown: '↓',
    arrowleft: '←',
    arrowright: '→',
    pageup: 'Page Up',
    pagedown: 'Page Down',
    plus: '+',
}
const SIGNS: Record<Modifier, string> = { ctrl: '⌃', alt: '⌥', shift: '⇧', mod: '⌘', win: '' }
const WORDS: Record<Modifier, string> = { mod: 'Ctrl', ctrl: 'Ctrl', win: 'Win', alt: 'Alt', shift: 'Shift' }

/** The keys as people read them: "Ctrl Shift O", or "⇧⌘O" on a Mac. */
export function showKeys(combo: string, mac = isMac): string {
    const parts = combo.split('+').filter(Boolean)
    const held = (mac ? (['ctrl', 'alt', 'shift', 'mod'] as const) : MODIFIERS).filter((m) => parts.includes(m))
    const key = parts.filter((p) => !(MODIFIERS as readonly string[]).includes(p)).map((p) => (mac && p === 'enter' ? '↩' : (NAMES[p] ?? p[0].toUpperCase() + p.slice(1))))
    return [...held.map((m) => (mac ? SIGNS[m] : WORDS[m])), ...key].join(mac ? '' : ' ')
}

/** What the system and every text field do with these, which a shortcut must not take away. */
const EDITING: Record<string, string> = { c: 'Copy', v: 'Paste', x: 'Cut', z: 'Undo', a: 'Select all' }

/** Why these keys can't be a shortcut at all, or null. */
export function refusal(combo: string, mac = isMac): string | null {
    const parts = combo.split('+')
    const key = parts[parts.length - 1]
    if (!parts.some((p) => p === 'mod' || p === 'ctrl' || p === 'alt') && !/^f\d+$/.test(key))
        return `${showKeys(combo, mac)} is used for typing. Add ${mac ? '⌘, ⌥ or ⌃' : 'Ctrl or Alt'}.`
    if (parts.length === 2 && parts[0] === 'mod' && EDITING[key]) return `${showKeys(combo, mac)} is ${EDITING[key]}. Choose other keys.`
    return null
}
