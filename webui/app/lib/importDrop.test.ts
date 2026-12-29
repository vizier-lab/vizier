// @vitest-environment happy-dom
import { beforeEach, describe, expect, it } from 'vitest'
import { agentFileForBox, agentFileOf, placeOf } from './importDrop'

const at = (id: string, may = true, railOnly = false) => {
    const place = placeOf(document.getElementById(id), may, railOnly)
    return place && place !== 'nowhere' ? { over: place.over, cover: place.cover?.id } : place
}

describe('where a dropped file is imported', () => {
    beforeEach(() => {
        document.body.innerHTML = `
            <nav data-imports><a id="tile"></a></nav><div id="column"></div>
            <main id="main"><section data-inset id="page"><p id="words"></p></section></main>`
    })

    it('is the rail, and a page without a message box', () => {
        expect(at('tile')).toEqual({ over: 'rail', cover: undefined })
        expect(at('words')).toEqual({ over: 'page', cover: 'page' })
    })

    it('is nowhere between them, nor for someone who may not create agents', () => {
        expect(at('column')).toBe('nowhere')
        expect(at('main')).toBe('nowhere')
        expect(at('words', false)).toBe('nowhere')
        expect(at('tile', false)).toBe('nowhere')
    })

    it('leaves a page with a message box to it, but not the rail', () => {
        document.getElementById('page')!.setAttribute('data-takes-files', '')
        document.getElementById('main')!.insertAdjacentHTML('beforeend', '<section data-inset><p id="beside"></p></section>')
        expect(at('words')).toBeNull()
        expect(at('beside')).toBe('nowhere')
        expect(at('tile')).toMatchObject({ over: 'rail' })
    })

    it('leaves a box that takes files alone, and does not cover it', () => {
        document.getElementById('page')!.insertAdjacentHTML('beforeend', '<div data-takes-files id="box"></div>')
        expect(at('box')).toBeNull()
        expect(at('words')).toEqual({ over: 'page', cover: undefined })
    })

    it('is not behind an open dialog, nor in an app', () => {
        document.body.insertAdjacentHTML('beforeend', '<dialog><p id="asked"></p></dialog>')
        expect(at('asked')).toBe('nowhere')
        expect(at('words', true, true)).toBe('nowhere')
        expect(at('tile', true, true)).toMatchObject({ over: 'rail' })
    })

    it('is the whole page on a phone', () => {
        document.body.innerHTML = '<main id="main"><p id="words"></p></main>'
        expect(at('words')).toEqual({ over: 'page', cover: 'main' })
    })
})

it('imports an agent’s file dropped where a message box takes files', () => {
    document.body.innerHTML = '<main><section data-inset data-takes-files><p id="words"></p></section></main><div data-takes-files id="box"></div>'
    const drop = (id: string, names: string[], may = true) => agentFileForBox(document.getElementById(id), names.map((n) => new File([''], n)), may)?.name
    expect(drop('words', ['pele.vz'])).toBe('pele.vz')
    expect(drop('words', ['Pele.Vizierfile'])).toBe('Pele.Vizierfile')
    expect(drop('words', ['notes.pdf'])).toBeUndefined()
    expect(drop('words', ['notes.pdf', 'pele.vz'])).toBeUndefined()
    expect(drop('words', ['pele.vz'], false)).toBeUndefined()
    // A small box that takes files is aimed at.
    expect(drop('box', ['pele.vz'])).toBeUndefined()
})

it('picks the agent’s file out of several', () => {
    const files = (...names: string[]) => names.map((n) => new File([''], n))
    expect(agentFileOf(files('a.pdf', 'pele.vz'))?.name).toBe('pele.vz')
    expect(agentFileOf(files('Vizierfile'))?.name).toBe('Vizierfile')
    expect(agentFileOf(files('a.pdf', 'b.pdf'))?.name).toBe('a.pdf')
    expect(agentFileOf([])).toBeUndefined()
})
