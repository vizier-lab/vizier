/**
 * References to stored secrets in a connection's settings: `${secret:NAME}` is one of the agent's
 * own, `${global:secret:NAME}` one of the install's. The server fills them in when it uses the
 * connection (`secrets/reference.rs`, which has the same examples in its tests).
 */
export type SecretScope = 'agent' | 'global'
export type SecretRef = { scope: SecretScope; name: string }

const REFERENCE = /\$\{(global:)?secret:([A-Za-z0-9._-]{1,128})\}/g

export const refText = ({ scope, name }: SecretRef): string => `\${${scope === 'global' ? 'global:' : ''}secret:${name}}`

/** The references in `text`, in order. */
export const findRefs = (text: string): SecretRef[] => [...text.matchAll(REFERENCE)].map((m) => ({ scope: m[1] ? 'global' : 'agent', name: m[2] }))

export const holdsRef = (text: unknown): text is string => typeof text === 'string' && findRefs(text).length > 0

/** A stored secret as the server shows it, which can't be typed into. */
const isMasked = (text: string) => text.startsWith('••••')

/** `text` with a reference to `ref`: in place of the one it has, or where the cursor is. */
export function insertRef(text: string, ref: SecretRef, start = text.length, end = start): string {
    const written = refText(ref)
    if (findRefs(text).length > 0) {
        let done = false
        // A function, so that `$` in what goes in means nothing.
        return text.replace(REFERENCE, (found) => (done ? found : ((done = true), written)))
    }
    if (isMasked(text)) return written
    return text.slice(0, start) + written + text.slice(end)
}

/** Whether something is typed around the references that may itself be secret. An authorization scheme isn't. */
export function typedAroundRefs(text: string): boolean {
    const rest = text.replace(REFERENCE, '').trim()
    return rest !== '' && !/^(bearer|basic|token)$/i.test(rest)
}
