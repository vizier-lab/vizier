import { describe, expect, it } from 'vitest'
import {
    add,
    adoptOldOrder,
    apply,
    arrange,
    group,
    keyOf,
    leave,
    remove,
    reorder,
    step,
    tile,
    tilesOf,
    ungroup,
    type Entry,
} from './arrangement'

const folder = (id: string, ...tiles: string[]): Entry => ({ type: 'folder', id, tiles })
const t = (...ids: string[]) => ids.map(tile)
const A = (id: string) => `agent:${id}`
const F = (id: string) => `folder:${id}`

describe('arrange', () => {
    it('without anything stored is the visible tiles in the order given', () => {
        expect(arrange(undefined, ['b', 'a'])).toEqual(t('b', 'a'))
    })

    it('puts a visible tile the entries do not name at the end, outside every folder', () => {
        const stored = [folder('f', 'a', 'b'), tile('c')]
        expect(arrange(stored, ['a', 'b', 'c', 'new'])).toEqual([folder('f', 'a', 'b'), tile('c'), tile('new')])
    })

    it('drops a tile that is not visible, and a folder left empty with it', () => {
        const stored = [folder('f', 'gone'), folder('g', 'a', 'gone'), tile('gone'), tile('b')]
        expect(arrange(stored, ['a', 'b'])).toEqual([folder('g', 'a'), tile('b')])
    })

    it('keeps a folder of one tile', () => {
        expect(arrange([folder('f', 'a')], ['a'])).toEqual([folder('f', 'a')])
    })

    it('shows a tile once even if the stored entries name it twice', () => {
        expect(arrange([tile('a'), folder('f', 'a', 'b')], ['a', 'b'])).toEqual([tile('a'), folder('f', 'b')])
    })
})

describe('keyOf', () => {
    it('names tiles by kind and folders by their id', () => {
        expect(keyOf('agents', tile('x'))).toBe('agent:x')
        expect(keyOf('apps', tile('x'))).toBe('app:x')
        expect(keyOf('apps', folder('f'))).toBe('folder:f')
    })
})

describe('reorder', () => {
    const list = [...t('a', 'b', 'c')]

    it('moves a tile before or after another', () => {
        expect(reorder(list, A('c'), A('a'), 'before')).toEqual(t('c', 'a', 'b'))
        expect(reorder(list, A('a'), A('c'), 'after')).toEqual(t('b', 'c', 'a'))
    })

    it('changes nothing when dropped on itself or in the place it already holds', () => {
        expect(reorder(list, A('b'), A('b'), 'before')).toBe(list)
        expect(reorder(list, A('a'), A('b'), 'before')).toBe(list)
    })

    it('takes a tile out of a folder, and removes the folder it empties', () => {
        const entries = [folder('f', 'a'), ...t('b')]
        expect(reorder(entries, A('a'), A('b'), 'after')).toEqual(t('b', 'a'))
    })

    it('moves a tile between two folders', () => {
        const entries = [folder('f', 'a', 'b'), folder('g', 'c')]
        expect(reorder(entries, A('a'), A('c'), 'before')).toEqual([folder('f', 'b'), folder('g', 'a', 'c')])
    })

    it('reorders inside a folder', () => {
        expect(reorder([folder('f', 'a', 'b', 'c')], A('c'), A('a'), 'before')).toEqual([folder('f', 'c', 'a', 'b')])
    })

    it('moves a folder among the entries but never into another folder', () => {
        const entries = [folder('f', 'a', 'b'), tile('c'), folder('g', 'd', 'e')]
        expect(reorder(entries, F('g'), A('c'), 'before')).toEqual([folder('f', 'a', 'b'), folder('g', 'd', 'e'), tile('c')])
        expect(reorder(entries, F('g'), A('a'), 'before')).toBe(entries)
    })

    it('ignores a key it does not know', () => {
        expect(reorder(list, A('zzz'), A('a'), 'before')).toBe(list)
    })
})

describe('step', () => {
    it('moves one place and stops at the ends', () => {
        const list = t('a', 'b', 'c')
        expect(step(list, A('b'), -1)).toEqual(t('b', 'a', 'c'))
        expect(step(list, A('a'), -1)).toBe(list)
        expect(step(list, A('c'), 1)).toBe(list)
    })

    it('moves inside a folder, and a folder among the entries', () => {
        const entries = [folder('f', 'a', 'b'), tile('c')]
        expect(step(entries, A('a'), 1)).toEqual([folder('f', 'b', 'a'), tile('c')])
        expect(step(entries, F('f'), 1)).toEqual([tile('c'), folder('f', 'a', 'b')])
    })
})

describe('group', () => {
    it('makes a folder in the place of the target, holding it then the dragged tile', () => {
        expect(group(t('a', 'b', 'c'), A('c'), A('a'), 'f')).toEqual([folder('f', 'a', 'c'), tile('b')])
    })

    it('takes the dragged tile out of its own folder, removing the folder it empties', () => {
        const entries = [folder('g', 'x'), tile('b')]
        expect(group(entries, A('x'), A('b'), 'f')).toEqual([folder('f', 'b', 'x')])
    })

    it('does nothing for a folder, onto a folder, onto itself or onto a tile in a folder', () => {
        const entries = [folder('g', 'x', 'y'), ...t('a', 'b')]
        expect(group(entries, F('g'), A('a'), 'f')).toBe(entries)
        expect(group(entries, A('a'), F('g'), 'f')).toBe(entries)
        expect(group(entries, A('a'), A('a'), 'f')).toBe(entries)
        expect(group(entries, A('a'), A('x'), 'f')).toBe(entries)
    })
})

describe('add', () => {
    it('joins a folder at the end, leaving the folder it was in', () => {
        const entries = [folder('f', 'a', 'b'), folder('g', 'c', 'd'), tile('e')]
        expect(add(entries, A('e'), F('f'))).toEqual([folder('f', 'a', 'b', 'e'), folder('g', 'c', 'd')])
        expect(add(entries, A('c'), F('f'))).toEqual([folder('f', 'a', 'b', 'c'), folder('g', 'd'), tile('e')])
    })

    it('removes the folder it empties', () => {
        expect(add([folder('f', 'a'), folder('g', 'b')], A('a'), F('g'))).toEqual([folder('g', 'b', 'a')])
    })

    it('does nothing for a folder, or a tile already in that folder', () => {
        const entries = [folder('f', 'a', 'b'), folder('g', 'c')]
        expect(add(entries, F('g'), F('f'))).toBe(entries)
        expect(add(entries, A('a'), F('f'))).toBe(entries)
    })
})

describe('leave', () => {
    it('puts the tile just after its folder', () => {
        expect(leave([folder('f', 'a', 'b'), tile('c')], A('a'))).toEqual([folder('f', 'b'), tile('a'), tile('c')])
    })

    it('lets a folder of one become the tile', () => {
        expect(leave([folder('f', 'a'), tile('c')], A('a'))).toEqual(t('a', 'c'))
    })

    it('does nothing for a tile that is not in a folder', () => {
        const list = t('a')
        expect(leave(list, A('a'))).toBe(list)
    })
})

describe('ungroup and remove', () => {
    it('ungroup puts the tiles back where the folder was, in order', () => {
        expect(ungroup([tile('x'), folder('f', 'a', 'b'), tile('y')], F('f'))).toEqual(t('x', 'a', 'b', 'y'))
    })

    it('remove takes a tile out wherever it is, and a folder it empties', () => {
        expect(remove([folder('f', 'a', 'b'), tile('c')], 'a')).toEqual([folder('f', 'b'), tile('c')])
        expect(remove([folder('f', 'a'), tile('c')], 'a')).toEqual(t('c'))
        const list = t('c')
        expect(remove(list, 'zzz')).toBe(list)
    })
})

describe('apply', () => {
    it('routes each gesture, with a fresh id for a new folder', () => {
        const list = t('a', 'b')
        expect(apply(list, { kind: 'group', key: A('b'), target: A('a') }, () => 'f_new')).toEqual([folder('f_new', 'a', 'b')])
        expect(apply(list, { kind: 'step', key: A('a'), by: 1 }, () => 'x')).toEqual(t('b', 'a'))
    })
})

describe('tilesOf', () => {
    it('lists every tile with folders opened out', () => {
        expect(tilesOf([tile('a'), folder('f', 'b', 'c')])).toEqual(['a', 'b', 'c'])
    })
})

describe('adoptOldOrder', () => {
    it('splits the old single array: agents by id, apps from app:<id>', () => {
        expect(adoptOldOrder(['kite', 'app:notes', 'agent:orion', 'app:proposed'])).toEqual({
            agents: t('kite', 'orion'),
            apps: t('notes'),
        })
    })
})

describe('an agent that is gone', () => {
    it('is absent from the next save, with the folder it emptied', () => {
        const stored = [folder('f', 'gone'), folder('g', 'a', 'gone'), tile('b')]
        const shown = arrange(stored, ['a', 'b'])
        expect(shown).toEqual([folder('g', 'a'), tile('b')])
        // What the person does next is applied to what they saw, so that is what is saved.
        expect(reorder(shown, A('b'), F('g'), 'before')).toEqual([tile('b'), folder('g', 'a')])
    })

    it('comes back where it was if it was only hidden, as long as nothing was saved meanwhile', () => {
        const stored = [folder('f', 'a', 'x'), tile('b')]
        expect(arrange(stored, ['a', 'b'])).toEqual([folder('f', 'a'), tile('b')])
        expect(arrange(stored, ['a', 'x', 'b'])).toEqual(stored)
    })
})
