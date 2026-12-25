import { describe, expect, it } from 'vitest'
import { fitEffort, replacedNote, type Effort } from './effort'

// The same cases as the server's own rule, in `llm/effort.rs`.
const cases: [Effort, Effort[], Effort | undefined][] = [
    ['high', ['low', 'medium', 'high'], 'high'],
    ['max', ['low', 'medium', 'high'], 'high'],
    ['medium', ['low', 'high'], 'low'],
    ['minimal', ['low', 'medium'], 'low'],
    ['off', ['low', 'high'], 'low'],
    ['off', ['off', 'low', 'high'], 'off'],
    ['on', ['low', 'high'], undefined],
    ['on', ['off', 'on'], 'on'],
    ['high', ['off', 'on'], 'on'],
    ['low', ['off', 'low'], 'low'],
    ['off', ['on'], undefined],
    ['high', [], undefined],
]

describe('fitEffort', () => {
    it.each(cases)('%s on %j is %s', (chosen, offered, used) => {
        expect(fitEffort(chosen, offered)).toBe(used)
    })

    it('leaves a model with nothing chosen at its default', () => {
        expect(fitEffort(null, ['low'])).toBeUndefined()
    })
})

describe('replacedNote', () => {
    it('speaks only when the model has levels and not this one', () => {
        expect(replacedNote('max', ['low', 'high'])).toBe('Max isn’t on this model, so it uses High.')
        expect(replacedNote('on', ['low'])).toBe('On isn’t on this model, so it uses its default.')
        expect(replacedNote('low', ['low'])).toBeUndefined()
        expect(replacedNote('low', [])).toBeUndefined()
        expect(replacedNote(undefined, ['low'])).toBeUndefined()
    })
})
