import { describe, expect, it } from 'vitest'
import type { Question, QuestionSetEntry } from '../api/frames'
import { answerText, declinePayload, initialDraft, isBlank, missingQuestions, toPayload } from './questions'

const q = (id: string, extra: Partial<Question> = {}): Question => ({ id, prompt: id, type: 'text', ...extra })
const set = (questions: Question[], extra: Partial<QuestionSetEntry> = {}): QuestionSetEntry => ({
    set_id: 's1',
    questions,
    state: 'pending',
    ...extra,
})

describe('what a question card submits', () => {
    it('blocks a required question left blank and names it, whitespace included', () => {
        const s = set([q('name'), q('db', { type: 'choice' }), q('note', { optional: true })])
        expect(missingQuestions(s, {})).toEqual(['name', 'db'])
        expect(missingQuestions(s, { name: '   ', db: 'pg' })).toEqual(['name'])
        expect(missingQuestions(s, { name: 'demo', db: 'pg' })).toEqual([])
        // A choose-several with nothing ticked is blank; a confirm answered "no" is not.
        expect(isBlank([])).toBe(true)
        expect(isBlank(false)).toBe(false)
    })

    it('counts a default as an answer, so it neither blocks nor needs typing', () => {
        const s = set([q('name', { default: 'demo' })])
        expect(initialDraft(s)).toEqual({ name: 'demo' })
        expect(missingQuestions(s, initialDraft(s))).toEqual([])
    })

    it('sends every question exactly once, an optional blank one as an explicit skip', () => {
        const s = set([q('name'), q('note', { optional: true }), q('go', { type: 'confirm' })])
        expect(toPayload(s, { name: 'demo', note: '  ', go: false })).toEqual({
            set_id: 's1',
            declined: false,
            answers: [
                { question_id: 'name', state: 'answered', value: 'demo' },
                { question_id: 'note', state: 'skipped' },
                { question_id: 'go', state: 'answered', value: false },
            ],
        })
    })

    it('keeps markup, script and command text exactly as typed: it is data', () => {
        const hostile = '<script>alert(1)</script> $(rm -rf /) `id`'
        const payload = toPayload(set([q('name')]), { name: hostile })
        expect(payload.answers[0].value).toBe(hostile)
    })

    it('dismisses the whole set with no answers', () => {
        expect(declinePayload(set([q('a')]))).toEqual({ set_id: 's1', answers: [], declined: true })
    })

    it('reads each answer back on a closed card, unanswered ones as null', () => {
        const qs = [
            q('a'),
            q('b'),
            q('c', { type: 'multi_choice', options: [{ value: 'x', label: 'Ex' }] }),
            q('d', { type: 'confirm', yes_label: 'Post it' }),
            q('e'),
            q('f', { type: 'confirm' }),
        ]
        const s = set(qs, {
            state: 'answered',
            answers: [
                { question_id: 'a', state: 'answered', value: 'pg', label: 'PostgreSQL' },
                { question_id: 'b', state: 'skipped' },
                { question_id: 'c', state: 'answered', value: ['x', 'y'] },
                { question_id: 'd', state: 'answered', value: true },
                { question_id: 'f', state: 'answered', value: false },
            ],
        })
        expect(qs.map((question) => answerText(s, question))).toEqual(['PostgreSQL', null, 'Ex, y', 'Post it', null, 'No'])
    })
})
