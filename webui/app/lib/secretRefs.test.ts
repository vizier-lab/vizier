import { describe, expect, it } from 'vitest'
import { findRefs, holdsRef, insertRef, refText, typedAroundRefs } from './secretRefs'

const own = (name: string) => ({ scope: 'agent' as const, name })
const global = (name: string) => ({ scope: 'global' as const, name })

describe('references to secrets', () => {
    it.each([
        ['${secret:TOKEN}', [own('TOKEN')]],
        ['Bearer ${secret:LINEAR_TOKEN}', [own('LINEAR_TOKEN')]],
        ['${global:secret:a.b-c_1}', [global('a.b-c_1')]],
        ['${secret:A}:${global:secret:B}', [own('A'), global('B')]],
        ['${secret:A}${secret:A}', [own('A'), own('A')]],
        // Not references: another variable, an empty or bad name, another scope, half of one.
        ['${HOME}', []],
        ['${secret:}', []],
        ['${secret:no good}', []],
        ['${agent:secret:A}', []],
        ['${secret:A', []],
        ['$secret:A', []],
        ['', []],
    ])('are found in %s', (text, refs) => {
        expect(findRefs(text)).toEqual(refs)
        expect(holdsRef(text)).toBe(refs.length > 0)
        if (refs.length === 1) expect(text).toContain(refText(refs[0]))
    })

    it('have a name of at most 128 characters', () => {
        expect(holdsRef(`\${secret:${'A'.repeat(128)}}`)).toBe(true)
        expect(holdsRef(`\${secret:${'A'.repeat(129)}}`)).toBe(false)
    })

    it.each([
        ['where the cursor is', 'Bearer ', 7, 7, 'Bearer ${secret:NEW}'],
        ['over what is selected', 'Bearer old!', 7, 10, 'Bearer ${secret:NEW}!'],
        ['in place of the one that is there', 'Bearer ${global:secret:OLD}', 0, 0, 'Bearer ${secret:NEW}'],
        ['in place of a stored value, which can’t be typed into', '••••a91c', 3, 3, '${secret:NEW}'],
    ])('go %s', (_, text, start, end, after) => {
        expect(insertRef(text, own('NEW'), start, end)).toBe(after)
    })

    it('replace only the first of several', () => {
        expect(insertRef('${secret:A}:${secret:B}', own('NEW'))).toBe('${secret:NEW}:${secret:B}')
    })

    it('say whether a secret may be typed around them', () => {
        expect(typedAroundRefs('Bearer ${secret:A}')).toBe(false)
        expect(typedAroundRefs('${secret:A}')).toBe(false)
        expect(typedAroundRefs('user:pass ${secret:A}')).toBe(true)
    })
})
