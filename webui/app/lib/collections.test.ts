import { expect, it } from 'vitest'
import type { ModelSummary } from '../api/endpoints/catalogue'
import type { CollectionModel } from '../api/endpoints/collections'
import { collectionModels, collectionProblem, collectionSummary, ruleNote, stepsNote, type Known } from './collections'

const gpt = { provider: 'openai', model: 'gpt' }
const llama = { provider: 'local', model: 'llama' }
const chat = (patch: Partial<CollectionModel> = {}): CollectionModel => ({ id: '', name: 'Everyday', kind: 'chat', steps: [gpt], rules: [], reader: null, ...patch })
const info = (image_input: boolean, input: number) => ({ caps: { image_input }, limit: { input } }) as unknown as ModelSummary
const known: Known = (real) => ({ name: real.model, connected: true, info: real.model === 'gpt' ? info(true, 400_000) : info(false, 8_000) })

it('sums up a collection', () => {
    expect(collectionSummary({ models: [], providers: 0 })).toBe('No models yet')
    expect(collectionSummary({ models: [1], providers: 2 })).toBe('1 model from 2 providers')
})

it('names the first thing that is missing', () => {
    expect(collectionProblem(' ', [])).toContain('name')
    expect(collectionProblem('Team', [chat(), chat({ name: 'everyday ' })])).toBe('Two models are named everyday.')
    expect(collectionProblem('Team', [chat({ steps: [] })])).toBe('Choose the usual model of Everyday.')
    const topic = chat({ rules: [{ when: 'topic', topic: 'code', use: llama }] })
    expect(collectionProblem('Team', [topic])).toBe('Choose the model that reads for Everyday.')
    expect(collectionProblem('Team', [{ ...topic, reader: gpt }])).toBeUndefined()
})

it('sends a reader only with a rule that needs one', () => {
    expect(collectionModels([chat({ name: ' Everyday ', reader: gpt })])[0]).toMatchObject({ name: 'Everyday', reader: null })
})

it('says which models are skipped', () => {
    expect(stepsNote(chat(), known)?.waiting).toBeUndefined()
    const note = stepsNote(chat({ steps: [gpt, llama] }), known)
    expect(note?.waiting).toBe(true)
    expect(note?.text).toContain('llama is skipped when there are images')
    expect(ruleNote(chat({ rules: [{ when: 'images', use: llama }] }), 0, known)).toBe('Never applies: llama can’t read images.')
})
