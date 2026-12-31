// What the collection pages say about a collection: its summary, what is still missing before it
// can be saved, and which of its models will be skipped.
import type { ModelSummary } from '../api/endpoints/catalogue'
import type { CollectionModel, RealModel } from '../api/endpoints/collections'
import { abbreviate } from './format'

const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? '' : 's'}`

/** "3 models from 2 providers", as a row's detail. */
export const collectionSummary = (c: { models: unknown[]; providers: number }) =>
    c.models.length === 0 ? 'No models yet' : `${plural(c.models.length, 'model')} from ${plural(c.providers, 'provider')}`

export const collectionUse = (agents: number) => (agents === 0 ? 'Not used yet' : plural(agents, 'agent'))

const chosen = (real?: RealModel | null) => !!real?.provider && !!real.model
const byTopic = (model: CollectionModel) => model.rules.some((r) => r.when === 'topic')

/** The first thing the server would refuse, in words for the save bar. */
export function collectionProblem(name: string, models: CollectionModel[]): string | undefined {
    if (!name.trim()) return 'Give the collection a name.'
    const seen = new Set<string>()
    for (const model of models) {
        const called = model.name.trim()
        if (!called) return 'Every model needs a name.'
        if (seen.has(called.toLowerCase())) return `Two models are named ${called}.`
        seen.add(called.toLowerCase())
        if (!model.steps.length || !model.steps.every(chosen)) return `Choose the usual model of ${called}.`
        for (const [i, rule] of model.rules.entries()) {
            if (rule.when === 'topic' && !rule.topic?.trim()) return `Say what rule ${i + 1} of ${called} is about.`
            if (!chosen(rule.use)) return `Choose a model for rule ${i + 1} of ${called}.`
        }
        if (byTopic(model) && !chosen(model.reader)) return `Choose the model that reads for ${called}.`
    }
    return undefined
}

/** The models as they are sent: a reader goes only with a rule that needs one. */
export const collectionModels = (models: CollectionModel[]): CollectionModel[] =>
    models.map((m) => ({ ...m, name: m.name.trim(), reader: byTopic(m) ? m.reader : null }))

/** What is known of a real model: its name, and its catalogue entry when there is one. */
export type Known = (real: RealModel) => { name: string; info?: ModelSummary; connected: boolean }

const blind = (info?: ModelSummary) => info?.caps.image_input === false
const context = (info?: ModelSummary) => info?.limit.input ?? info?.limit.context ?? undefined

/** Providers whose models take no reference images, as `ImageGenProvider::reference_limit` has it. */
const NO_REFERENCES = new Set(['huggingface', 'hyperbolic', 'togetherai'])
const noReferences = (real: RealModel) => NO_REFERENCES.has(real.provider) || (real.provider === 'openai' && real.model.toLowerCase().startsWith('dall-e'))

/** The line under the usual model and its fallbacks: who is skipped and when, or what they can do. */
export function stepsNote(model: CollectionModel, known: Known): { text: string; waiting?: boolean } | undefined {
    const steps = model.steps.filter(chosen).map((real) => ({ real, ...known(real) }))
    if (steps.length === 0) return undefined
    const warnings = steps.filter((s) => !s.connected).map((s) => `${s.name} is skipped: it isn’t connected here.`)
    if (model.kind === 'image') {
        const plain = steps.find((s) => noReferences(s.real))
        if (plain) warnings.push(`${plain.name} is skipped when a picture is edited: it takes no reference images.`)
        return warnings.length ? { text: warnings.join(' '), waiting: true } : undefined
    }
    const cannotSee = steps.filter((s) => blind(s.info))
    if (cannotSee.length && cannotSee.length < steps.length) warnings.push(`${cannotSee[0].name} is skipped when there are images, which it can’t read.`)
    const usual = context(steps[0].info)
    const small = steps.slice(1).find((s) => (context(s.info) ?? Infinity) < (usual ?? 0) / 2)
    if (small) warnings.push(`${small.name} is skipped once a chat passes ${abbreviate(context(small.info)!)} tokens.`)
    if (warnings.length) return { text: warnings.join(' '), waiting: true }
    const sees = steps[0].info?.caps.image_input
    const facts = [sees === true ? 'Reads images' : sees === false ? 'Text only' : '', usual ? `${abbreviate(usual)} tokens of context` : ''].filter(Boolean)
    return facts.length ? { text: facts.join(' · ') } : undefined
}

/** Why a rule never applies, or is passed over. */
export function ruleNote(model: CollectionModel, at: number, known: Known): string | undefined {
    const rule = model.rules[at]
    if (!rule || !chosen(rule.use)) return undefined
    const { name, info, connected } = known(rule.use)
    if (!connected) return `Never applies: ${name} isn’t connected here.`
    if (model.kind === 'image') return rule.when === 'references' && noReferences(rule.use) ? `Never applies: ${name} takes no reference images.` : undefined
    if (!blind(info)) return undefined
    return rule.when === 'images' ? `Never applies: ${name} can’t read images.` : `Passed over when there are images, which ${name} can’t read.`
}
