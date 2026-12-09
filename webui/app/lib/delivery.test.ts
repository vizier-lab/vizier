import { describe, expect, it } from 'vitest'
import { arrivalLabel, arrivalsHead, scriptArrival, workerArrival } from './delivery'
import type { DeliveredScript } from './detached'
import type { WorkerUpdate } from './subagents'

const script = (state: string): DeliveredScript => ({
    handle: 'd_k3x9a1b2',
    state,
    took: '0:06',
    intent: 'run the tests',
    body: '',
})

const update = (state: string, agent?: string): WorkerUpdate => ({
    handle: agent ? 'c_1' : 's_1',
    agent,
    position: 1,
    size: 1,
    title: 'compare prices',
    state,
    body: '',
})

describe('work coming back to the chat', () => {
    it('says what a script did', () => {
        expect(scriptArrival(script('succeeded'))).toMatchObject({
            subject: 'Background work',
            words: 'finished',
            failed: false,
        })
        expect(scriptArrival(script('timed out'))).toMatchObject({ words: 'timed out', failed: true })
    })

    it('names a consulted agent, and a worker plainly', () => {
        expect(workerArrival(update('answered'))).toMatchObject({ subject: 'Subagent', words: 'answered' })
        expect(workerArrival(update('asking', 'researcher'))).toMatchObject({
            subject: 'researcher',
            words: 'is asking',
            failed: false,
        })
        expect(workerArrival(update('timed_out'))).toMatchObject({ words: 'timed out', failed: true })
    })

    it('keeps the task for a row among several, not for the line', () => {
        expect(workerArrival(update('answered')).about).toBe('compare prices')
        expect(arrivalLabel(workerArrival(update('answered')))).toBe('Subagent answered · compare prices')
        expect(arrivalLabel(scriptArrival(script('succeeded')))).toBe('Background work finished · run the tests')
    })

    it('counts several, and is red only when all of them failed', () => {
        const ok = scriptArrival(script('succeeded'))
        const bad = scriptArrival(script('failed'))
        expect(arrivalsHead([ok, ok])).toEqual({ subject: '2 results', words: 'came back', failed: false })
        expect(arrivalsHead([ok, bad, workerArrival(update('asking'))])).toEqual({
            subject: '3 updates',
            words: 'came back · 1 asking · 1 failed',
            failed: false,
        })
        expect(arrivalsHead([bad, bad]).failed).toBe(true)
    })
})
