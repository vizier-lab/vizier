import type { Kind } from '../api/endpoints/integrations'
import { NO_SELF_MANAGE, selfManageOn, toggleSelfManage, type AgentDraft } from './agentDraft'
import { IMAGE_GEN_DEFAULT_MODELS } from './agentForm'
import { mayOfferAddon, maySelfManage } from './access'

/**
 * Guided's fixed list of what an agent can do, in plain words. It does not grow with the addon
 * catalogue: anything past these is in Custom.
 */
export const ABILITIES = ['web', 'docs', 'voice', 'draw', 'learn', 'dream', 'self', 'agents', 'shell'] as const
export type Ability = (typeof ABILITIES)[number]

export const ABILITY_LABEL: Record<Ability, string> = {
    web: 'Read the web',
    docs: 'Work with documents',
    voice: 'Listen and speak',
    draw: 'Draw pictures',
    learn: 'Learn from each chat',
    dream: 'Tidy its memory in dreams',
    self: 'Change its own connections',
    agents: 'Look after your other agents',
    shell: 'Run commands',
}

/** What is worth knowing once it is ticked. Metavizier's own warning is read from its kind. */
export const ABILITY_NOTE: Partial<Record<Ability, string>> = {
    voice: 'Runs on this machine for free. Downloads about 800 MB once.',
    learn: 'A few minutes after a chat goes quiet, it saves what it learned to its memory. It uses tokens.',
    dream: 'Every night at 03:00 it reviews what it learned, merges what overlaps and corrects what is out of date. It uses tokens.',
    shell: 'It gets full access to the machine Vizier runs on.',
}

/** Said under dreams while there is nothing for them to review. */
export const DREAM_WITHOUT_LEARNING = 'It has nothing new to review while it doesn’t learn from its chats.'

/** The abilities that are an addon, by the addon's kind. */
export const ABILITY_ADDON: Partial<Record<Ability, string>> = { web: 'http', docs: 'office', agents: 'metavizier', shell: 'shell' }

const hasAddon = (d: AgentDraft, kind: string) => d.addons.some((a) => a.kind === kind)

/** Whether the draft has this ability now. */
export function hasAbility(d: AgentDraft, a: Ability): boolean {
    const addon = ABILITY_ADDON[a]
    if (addon) return hasAddon(d, addon)
    switch (a) {
        case 'voice':
            return d.form.tts && d.form.stt
        case 'draw':
            return d.form.imageGen
        case 'learn':
            return d.form.reflectionEnabled
        case 'dream':
            return d.form.dreamEnabled
        case 'self':
            return selfManageOn(d.selfManage)
        default:
            return false
    }
}

/** The draft with an ability ticked or unticked. */
export function setAbility(d: AgentDraft, a: Ability, on: boolean, kinds: Pick<Kind, 'id' | 'name'>[] = []): AgentDraft {
    const addon = ABILITY_ADDON[a]
    if (addon) {
        const rest = d.addons.filter((x) => x.kind !== addon)
        const name = kinds.find((k) => k.id === addon)?.name ?? ABILITY_LABEL[a]
        return { ...d, addons: on ? [...rest, { kind: addon, name, settings: {} }] : rest }
    }
    const form = d.form
    switch (a) {
        case 'voice':
            // Local speech by default: no key, nothing sent off the machine.
            return { ...d, form: { ...form, tts: on, stt: on, ttsProvider: form.ttsProvider || 'kokoro', sttProvider: form.sttProvider || 'whisper' } }
        case 'draw':
            return { ...d, form: { ...form, imageGen: on } }
        case 'learn':
            return { ...d, form: { ...form, reflectionEnabled: on } }
        case 'dream':
            return { ...d, form: { ...form, dreamEnabled: on } }
        case 'self':
            return { ...d, selfManage: on ? toggleSelfManage(true) : { ...NO_SELF_MANAGE } }
        default:
            return d
    }
}

/** The provider that draws, with its usual model filled in so there is nothing to look up. */
export function chooseArtist(d: AgentDraft, provider: string): AgentDraft {
    return { ...d, form: { ...d.form, imageGenProvider: provider, imageGenCollection: '', imageGenModel: IMAGE_GEN_DEFAULT_MODELS[provider] ?? '' } }
}

/**
 * The abilities this person may give a new agent: addons they may not add are left out, and so is
 * voice when the build has no local speech (`provider/media`), since Guided's voice is local.
 */
export function offeredAbilities(
    kinds: Pick<Kind, 'id' | 'required_permission' | 'turned_off'>[] | undefined,
    permissions: string[],
    has: (capability: string) => boolean = () => true,
): Ability[] {
    return ABILITIES.filter((a) => {
        if (a === 'self') return maySelfManage(permissions)
        if (a === 'voice') return has('provider/media')
        const addon = ABILITY_ADDON[a]
        if (!addon) return true
        const kind = kinds?.find((k) => k.id === addon)
        // An addon this install doesn't have isn't offered.
        return !!kind && mayOfferAddon(kind, permissions)
    })
}

/** A Guided draft starts with reading the web and working with documents, when they may be added. */
export function guidedStart(d: AgentDraft, offered: Ability[]): AgentDraft {
    const keep = d.addons.filter((a) => (a.kind === 'http' && offered.includes('web')) || (a.kind === 'office' && offered.includes('docs')))
    return { ...d, addons: keep }
}
