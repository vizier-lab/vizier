import { describe, expect, it } from 'vitest'
import { askForHostSkill, asTyped } from './hostSkills'

const names = ['specify', 'plan', 'release.notes']

describe('skills the page brings along', () => {
    it.each([
        ['/specify a 3d game', 'Follow the project skill `/specify`: a 3d game', '/specify a 3d game'],
        ['/Plan', 'Follow the project skill `/plan`.', '/plan'],
        ['/release.notes one\n\ntwo: `x`', 'Follow the project skill `/release.notes`: one\n\ntwo: `x`', '/release.notes one\n\ntwo: `x`'],
    ])('asks for %s in words, and shows it as typed', (typed, sent, shown) => {
        expect(askForHostSkill(typed, names)).toBe(sent)
        // The engine takes anything that begins with a slash for a command of its own.
        expect(sent.startsWith('/')).toBe(false)
        expect(asTyped(sent)).toBe(shown)
    })

    it.each(['/standup now', '/specifyx', 'use /specify', '/etc/hosts', 'hello', '/'])('leaves %s alone', (text) => {
        expect(askForHostSkill(text, names)).toBe(text)
        expect(asTyped(text)).toBe(text)
    })
})
