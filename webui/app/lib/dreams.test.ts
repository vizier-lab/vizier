import { expect, it } from 'vitest'
import { changeHref, changeKind, cycleText, cycleTitle, nightHint } from './dreams'

const night = (over = {}) => ({ date: '2026-10-20', cycle_id: 'c', memories: 3, core: true, core_changes: 1, state: 'complete' as const, ...over })

it('says what a night did', () => {
    expect(nightHint(night())).toBe('Oct 20, 3 memories, Core changed')
    expect(nightHint(night({ memories: 1, core: false }))).toBe('Oct 20, 1 memory')
    expect(nightHint(night({ cycle_id: null }))).toBe('Oct 20, no dream')
    expect(nightHint(night({ state: 'running' }))).toBe('Oct 20, dreaming now')
    expect(nightHint(night({ state: 'failed', memories: 0, core: false }))).toBe('Oct 20, failed')
})

it('names a night by how long ago it was', () => {
    const now = new Date(2026, 9, 20, 14)
    const title = (day: number, hour: number) => cycleTitle(new Date(2026, 9, day, hour).toISOString(), now)
    expect(title(20, 3)).toBe('Last night')
    expect(title(20, 13)).toBe('Today')
    expect(title(19, 3)).toBe('Yesterday')
    expect(title(17, 3)).toBe('Saturday')
    expect(title(12, 3)).toBe('Oct 12')
})

it('says when it ran and how much it read', () => {
    const started_at = new Date(2026, 9, 20, 3).toISOString()
    expect(cycleText({ started_at, sessions_read: 9 })).toBe('03:00, read 9 conversations')
    expect(cycleText({ started_at, sessions_read: 1 })).toBe('03:00, read 1 conversation')
})

it('links every change to its document in Memory', () => {
    expect(changeHref('plug', { kind: 'wrote', bundle: 'infra', path: 'a b.md', seq: 1, at: '' })).toBe('/plug/memory/infra/a%20b')
    // A change to Core opens the document it touched, never a page of its own.
    expect(changeHref('plug', { kind: 'core', bundle: 'core', path: 'values', seq: 5, at: '' })).toBe('/plug/memory/core/values')
    // A change that carries no address still lands on the soul.
    expect(changeHref('plug', { kind: 'core', bundle: null, path: null, seq: 4, at: '' })).toBe('/plug/memory/core/soul')
})

it('calls a change what a person would', () => {
    expect((['wrote', 'revised', 'removed', 'core'] as const).map((kind) => changeKind({ kind, bundle: 'a', path: 'b', seq: 1, at: '' }))).toEqual(['New', 'Revised', 'Removed', 'Core'])
})
