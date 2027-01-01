import { describe, expect, it } from 'vitest'
import { changesOf } from './settings-profile'

const saved = { name: 'danu', aliases: 'dan', bio: 'Builds Vizier.', notes: '' }

describe('what saving the profile sends', () => {
    it('is only what was edited', () => {
        expect(changesOf(saved, { ...saved, notes: 'Short answers.' }, 'danu')).toEqual({ notes: 'Short answers.' })
        expect(changesOf(saved, { ...saved, aliases: 'dan, , D ' }, 'danu')).toEqual({ alias: ['dan', 'D'] })
    })
    it('clears the name when it is emptied or is the username', () => {
        expect(changesOf({ ...saved, name: 'Danu H' }, { ...saved, name: ' ' }, 'danu')).toEqual({ display_name: '' })
        expect(changesOf({ ...saved, name: 'Danu H' }, { ...saved, name: 'danu' }, 'danu')).toEqual({ display_name: '' })
        expect(changesOf(saved, { ...saved, name: ' Danu H ' }, 'danu')).toEqual({ display_name: 'Danu H' })
    })
})
