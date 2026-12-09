import { describe, expect, it } from 'vitest'
import type { SubagentSnapshot } from '../api/frames'
import {
    splitDelivery,
    stopReasonText,
    workerElapsed,
} from './subagents'

const worker = (id: string, over: Partial<SubagentSnapshot> = {}): SubagentSnapshot => ({
    id,
    position: 1,
    group_size: 1,
    task: `task ${id}`,
    state: 'running',
    stop_reason: null,
    question: null,
    result: null,
    truncated: false,
    error: null,
    started_at: '2026-11-14T10:00:00Z',
    ended_at: null,
    topic: `w_${id}`,
    group: 'g_1',
    parent_detached_id: null,
    handed_over: false,
    updated_at: '2026-11-14T10:00:00Z',
    ...over,
})

describe('workerElapsed', () => {
    it('stops at the end, or runs to now', () => {
        expect(workerElapsed({ started_at: '2026-11-14T10:00:00Z', ended_at: '2026-11-14T10:00:58Z' }, 0)).toBe('0:58')
        expect(
            workerElapsed({ started_at: '2026-11-14T10:00:00Z', ended_at: null }, Date.parse('2026-11-14T10:10:00Z'))
        ).toBe('10:00')
    })
})

describe('consultations', () => {
    it('reads a consultation update beside a worker one', () => {
        const text = [
            '[Consultation update] c_8k2m1x0q — researcher, consultation 1 of 2 "Find the reports"',
            'state: asking',
            'question: eu or us?',
            'reply with reply_consultation(id="c_8k2m1x0q", text=...)',
            '',
            '[Subagent update] s_1a2b3c4d — task 1 of 1 "tools"',
            'state: answered',
            'result: done',
        ].join('\n')
        const { scripts, workers } = splitDelivery(text)
        expect(scripts).toBe('')
        expect(workers).toHaveLength(2)
        expect(workers[0]).toMatchObject({ handle: 'c_8k2m1x0q', agent: 'researcher', position: 1, size: 2, state: 'asking', body: 'question: eu or us?' })
        expect(workers[1]).toMatchObject({ handle: 's_1a2b3c4d', state: 'answered' })
        expect(workers[1].agent).toBeUndefined()
    })

    it('words a deleted consultee', () => {
        expect(stopReasonText('consultee_deleted', 'talos')).toBe('the consulted agent was deleted')
    })
})

describe('splitDelivery', () => {
    it('reads worker updates, dropping the lines addressed to the agent', () => {
        const text = [
            '[Subagent update] s_luogg1my — task 2 of 3 "find the "EU" sheet"',
            'state: asking',
            'question: Which one?',
            'reply with reply_subagent(id="s_luogg1my", text=...)',
            '',
            '[Subagent update] s_bkxogtzf — task 3 of 3 "sum invoices"',
            'state: answered',
            'result: 41 invoices',
            '',
            'six vendors',
            '(read the whole result with get_subagent(id="s_bkxogtzf"))',
        ].join('\n')
        const { scripts, workers } = splitDelivery(text)
        expect(scripts).toBe('')
        expect(workers).toEqual([
            { handle: 's_luogg1my', position: 2, size: 3, title: 'find the "EU" sheet', state: 'asking', body: 'question: Which one?' },
            { handle: 's_bkxogtzf', position: 3, size: 3, title: 'sum invoices', state: 'answered', body: 'result: 41 invoices\n\nsix vendors' },
        ])
    })

    it('keeps the scripts section of a mixed delivery for parseDelivery', () => {
        const { scripts, workers } = splitDelivery(
            '[Background work finished]\nd_k3x9a1b2  succeeded in 0:06  — fetch\nok\n\n[Subagent update] s_a — task 1 of 1 "t"\nstate: failed\nerror: boom'
        )
        expect(scripts).toBe('[Background work finished]\nd_k3x9a1b2  succeeded in 0:06  — fetch\nok')
        expect(workers.map((w) => [w.handle, w.state, w.body])).toEqual([['s_a', 'failed', 'error: boom']])
    })
})
