import { describe, expect, it } from 'vitest'
import { arrange, type RailEntry } from './rail'

const agent = (id: string): RailEntry => ({ kind: 'agent', id })
const app = (id: string): RailEntry => ({ kind: 'app', id })
const visible = [agent('quill'), agent('scout'), app('ap_1'), app('ap_2')]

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
    it('reads an order kept from before apps as agents', () => {
        expect(arrange(['scout', 'quill'], visible).map((e) => e.id)).toEqual(['scout', 'quill', 'ap_1', 'ap_2'])
    })
    it('ignores what is not visible and puts the unnamed after', () => {
        expect(arrange(['app:gone', 'app:ap_2'], visible).map((e) => e.id)).toEqual(['ap_2', 'quill', 'scout', 'ap_1'])
    })
})
