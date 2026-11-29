import { afterEach, describe, expect, it, vi } from 'vitest'
import { INTERACTION_WINDOW_MS, SendGate, StateCoalescer, parseFrameMessage, themeTokens } from './host'

describe('parseFrameMessage', () => {
    it('accepts the runtime messages and nothing else', () => {
        expect(parseFrameMessage({ vz: 1, type: 'heartbeat' })).toEqual({ type: 'heartbeat' })
        expect(parseFrameMessage({ vz: 1, type: 'height', px: 120.2 })).toEqual({ type: 'height', px: 121 })
        expect(parseFrameMessage({ vz: 1, type: 'send', id: 3, text: '  e2e4 ', data: { from: 'e2' } })).toEqual({
            type: 'send',
            id: 3,
            text: 'e2e4',
            data: { from: 'e2' },
        })
        expect(parseFrameMessage({ vz: 2, type: 'heartbeat' })).toBeNull()
        expect(parseFrameMessage({ type: 'vizier:send', text: 'old protocol' })).toBeNull()
        expect(parseFrameMessage({ vz: 1, type: 'height', px: 'tall' })).toBeNull()
        expect(parseFrameMessage({ vz: 1, type: 'navigate' })).toBeNull()
    })

    it('clips a problem and refuses unknown kinds', () => {
        const long = 'x'.repeat(2000)
        const parsed = parseFrameMessage({ vz: 1, type: 'problem', problem: { kind: 'error', message: long, line: 3 } })
        expect(parsed).toEqual({ type: 'problem', problem: { kind: 'error', message: 'x'.repeat(500), source: 'page', line: 3 } })
        expect(parseFrameMessage({ vz: 1, type: 'problem', problem: { kind: 'evil', message: 'x' } })).toBeNull()
    })
})

// An app's frame (spec 071 contracts/frame-protocol.md).
describe('parseFrameMessage for an app', () => {
    it('reads a query, and an exec as a write', () => {
        expect(parseFrameMessage({ vz: 1, type: 'db.query', id: 1, sql: 'SELECT ?', params: [2] })).toEqual({
            type: 'db',
            id: 1,
            sql: 'SELECT ?',
            params: [2],
            mode: 'read',
        })
        expect(parseFrameMessage({ vz: 1, type: 'db.exec', id: 2, sql: 'DELETE FROM habit' })).toEqual({
            type: 'db',
            id: 2,
            sql: 'DELETE FROM habit',
            params: [],
            mode: 'write',
        })
    })
    it('refuses a query without a statement or an id', () => {
        expect(parseFrameMessage({ vz: 1, type: 'db.query', id: 1, sql: ['SELECT 1'] })).toBeNull()
        expect(parseFrameMessage({ vz: 1, type: 'fn.call', id: 3, name: 'stamp' })).toEqual({
            type: 'fn',
            id: 3,
            name: 'stamp',
            input: {},
        })
        expect(parseFrameMessage({ vz: 1, type: 'fn.call', id: 3, name: 7 })).toBeNull()
        expect(parseFrameMessage({ vz: 1, type: 'db.exec', sql: 'SELECT 1' })).toBeNull()
    })
    it('reads a message to the chat and a file handed over', () => {
        expect(parseFrameMessage({ vz: 1, type: 'chat.send', id: 4, text: ' look ', files: ['f1', 7] })).toEqual({
            type: 'chat',
            id: 4,
            text: 'look',
            files: ['f1'],
        })
        expect(parseFrameMessage({ vz: 1, type: 'chat.send', id: 4 })).toBeNull()
        const bytes = new ArrayBuffer(2)
        expect(parseFrameMessage({ vz: 1, type: 'files.upload', id: 5, name: 'a.csv', bytes })).toEqual({
            type: 'upload',
            id: 5,
            name: 'a.csv',
            bytes,
        })
        expect(parseFrameMessage({ vz: 1, type: 'files.upload', id: 5, name: 'a.csv', bytes: 'text' })).toBeNull()
        expect(parseFrameMessage({ vz: 1, type: 'files.list', id: 6 })).toEqual({ type: 'appFiles', id: 6, op: 'list', file: '' })
        expect(parseFrameMessage({ vz: 1, type: 'files.share', id: 7, file: 'af_1' })).toEqual({
            type: 'appFiles',
            id: 7,
            op: 'share',
            file: 'af_1',
        })
        expect(parseFrameMessage({ vz: 1, type: 'files.keep', id: 7 })).toBeNull()
    })
    it('lets a message to the chat through only after the person acts, once a second', () => {
        const gate = new SendGate()
        expect(gate.check(1_000, false)).toBe('no_interaction')
        gate.interacted(2_000)
        expect(gate.interactedAt).toBe(2_000)
        expect(gate.check(2_500, false)).toBeNull()
        expect(gate.check(3_000, false)).toBe('rate_limited')
        expect(gate.check(2_000 + INTERACTION_WINDOW_MS + 1, false)).toBe('no_interaction')
    })
    it('reads which tools the page handles, and an answer', () => {
        expect(parseFrameMessage({ vz: 1, type: 'tools.ready', names: ['highlight', 3] })).toEqual({
            type: 'toolsReady',
            names: ['highlight'],
        })
        expect(parseFrameMessage({ vz: 1, type: 'tool.result', id: 2, ok: false, error: 'no row' })).toEqual({
            type: 'toolResult',
            id: 2,
            ok: false,
            value: null,
            error: 'no row',
        })
        expect(parseFrameMessage({ vz: 1, type: 'tool.result', ok: true })).toBeNull()
    })
    it('takes nothing about the conversation from the frame: the host tells it', () => {
        expect(parseFrameMessage({ vz: 1, type: 'conversation', id: 'other' })).toBeNull()
        expect(parseFrameMessage({ vz: 1, type: 'db.changed', tables: ['habit'] })).toBeNull()
    })
})

describe('SendGate', () => {
    it('needs a recent interaction and allows one send a second', () => {
        const gate = new SendGate()
        expect(gate.check(1_000, false)).toBe('no_interaction')
        gate.interacted(1_000)
        expect(gate.check(1_100, false)).toBeNull()
        expect(gate.check(1_500, false)).toBe('rate_limited')
        expect(gate.check(2_200, false)).toBeNull()
        expect(gate.check(1_000 + INTERACTION_WINDOW_MS + 1, false)).toBe('no_interaction')
        expect(gate.check(1_000 + INTERACTION_WINDOW_MS + 1, true)).toBeNull()
    })
})

describe('StateCoalescer', () => {
    afterEach(() => vi.useRealTimers())

    it('saves the last value of each window', () => {
        vi.useFakeTimers()
        const saved: unknown[] = []
        const c = new StateCoalescer((v) => saved.push(v), 500)
        c.push(1)
        c.push(2)
        c.push(3)
        vi.advanceTimersByTime(499)
        expect(saved).toEqual([])
        vi.advanceTimersByTime(1)
        expect(saved).toEqual([3])
        c.push(4)
        c.dispose()
        vi.advanceTimersByTime(1000)
        expect(saved).toEqual([3])
    })
})

describe('themeTokens', () => {
    it('reads the role tokens that have a value', () => {
        const values: Record<string, string> = { '--vz-ground': ' #fff ', '--vz-text': '#111114' }
        const tokens = themeTokens({ getPropertyValue: (name: string) => values[name] ?? '' })
        expect(tokens).toEqual({ '--vz-ground': '#fff', '--vz-text': '#111114' })
    })
})
