import { describe, expect, it } from 'vitest'
import { arrange, splitStored, storedKeys, type RailEntry } from './rail'

const agent = (id: string): RailEntry => ({ kind: 'agent', id })
const app = (id: string): RailEntry => ({ kind: 'app', id })
const visible = [agent('quill'), agent('scout'), app('ap_1'), app('ap_2')]

describe('storedKeys', () => {
    it('keeps an agent by its id and an app with its prefix', () => {
        expect(storedKeys(['agent:quill', 'app:ap_1', 'agent:scout', 'app:proposed'])).toEqual(['quill', 'app:ap_1', 'scout'])
    })
})

describe('splitStored', () => {
    it('splits the kept order into the rail’s two sections', () => {
        expect(splitStored(['quill', 'app:ap_1', 'scout', 'app:ap_2'])).toEqual({
            agents: ['quill', 'scout'],
            apps: ['app:ap_1', 'app:ap_2'],
        })
    })
    it('reads a prefixed agent by its id and drops a tile that is only proposed', () => {
        expect(splitStored(['agent:quill', 'app:proposed'])).toEqual({ agents: ['quill'], apps: [] })
    })
})

describe('arrange', () => {
    it('keeps the order given when nothing is stored: agents, then apps', () => {
        expect(arrange([], visible)).toEqual(visible)
    })
    it('mixes agents and apps as stored', () => {
        expect(arrange(['app:ap_2', 'agent:scout', 'app:ap_1', 'agent:quill'], visible).map((e) => e.id)).toEqual([
            'ap_2',
            'scout',
            'ap_1',
            'quill',
        ])
    })
    it('reads a bare id as an agent', () => {
        expect(arrange(['scout', 'quill'], visible).map((e) => e.id)).toEqual(['scout', 'quill', 'ap_1', 'ap_2'])
    })
    it('ignores what is not visible and puts the unnamed after', () => {
        expect(arrange(['app:gone', 'app:ap_2'], visible).map((e) => e.id)).toEqual(['ap_2', 'quill', 'scout', 'ap_1'])
    })
    it('keeps each section in its own order', () => {
        const stored = ['app:ap_2', 'agent:scout', 'app:ap_1', 'agent:quill']
        expect(arrange(stored, visible.filter((e) => e.kind === 'agent')).map((e) => e.id)).toEqual(['scout', 'quill'])
        expect(arrange(stored, visible.filter((e) => e.kind === 'app')).map((e) => e.id)).toEqual(['ap_2', 'ap_1'])
    })
})
