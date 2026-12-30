import type { AgentCapability } from '@vizier/design'
import type { AgentDetail } from '../api/endpoints/agents'
import { selfManageOn, type AgentDraft, type SelfManage } from './agentDraft'

/** What a portrait shows of an agent's abilities: its capability marks and whether it has Metavizier. */
export type AgentFacts = {
    capabilities: AgentCapability[]
    managesAgents: boolean
}

/** Every agent remembers, learns skills and keeps a schedule; the rest are switched on. */
const BASE: AgentCapability[] = ['memory', 'skills', 'schedule']

type Abilities = {
    voice: boolean
    draws: boolean
    learns: boolean
    dreams: boolean
    reads: boolean
}

function facts(abilities: Abilities, addonKinds: readonly string[], selfManages: boolean): AgentFacts {
    const addons = new Set(addonKinds)
    const capabilities: AgentCapability[] = [...BASE]
    if (addons.has('http')) capabilities.push('web')
    if (addons.has('office')) capabilities.push('docs')
    if (abilities.voice) capabilities.push('voice')
    if (abilities.draws) capabilities.push('draws')
    if (abilities.learns) capabilities.push('learns')
    if (abilities.dreams) capabilities.push('dreams')
    if (abilities.reads) capabilities.push('reads')
    if (addons.has('shell')) capabilities.push('commands')
    if (selfManages) capabilities.push('self')
    return { capabilities, managesAgents: addons.has('metavizier') }
}

/** What the draft's settings will give the agent it becomes (New agent · Guided or Custom, Config before saving). */
export function draftFacts(draft: AgentDraft, addonKinds: readonly string[] = draft.addons.map((a) => a.kind)): AgentFacts {
    const f = draft.form
    return facts(
        { voice: f.tts || f.stt, draws: f.imageGen, learns: f.reflectionEnabled, dreams: f.dreamEnabled, reads: f.readImage },
        addonKinds,
        selfManageOn(draft.selfManage)
    )
}

/** What a saved agent can do, from its detail, its addons, and which families it may change itself. */
export function savedFacts(
    detail: Pick<AgentDetail, 'tts' | 'stt' | 'image_gen' | 'reflection_enabled' | 'dream_enabled' | 'read_image'>,
    addons: readonly { kind: string }[],
    selfManage: SelfManage
): AgentFacts {
    return facts(
        { voice: detail.tts || detail.stt, draws: detail.image_gen, learns: detail.reflection_enabled, dreams: detail.dream_enabled, reads: detail.read_image },
        addons.map((a) => a.kind),
        selfManageOn(selfManage)
    )
}
