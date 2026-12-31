import type { Choice } from '@vizier/design'
import type { KindField } from '../api/endpoints/integrations'
import type { ConnectionPolicy, HeldSetting, PolicyRule } from '../api/endpoints/installIntegrations'

/** What an administrator decides about an addon or a global server for many agents at once. */

/** `off` is the install's own switch; the rest is the policy. */
export type Availability = 'off' | 'available' | 'default' | 'required'

export const AVAILABILITY: Choice<Availability>[] = [
    { value: 'off', label: 'Off', hint: 'No agent can use it' },
    { value: 'available', label: 'Available', hint: 'Owners add it to their agents' },
    { value: 'default', label: 'On by default', hint: 'Agents have it. Owners can turn it off' },
    { value: 'required', label: 'Required', hint: 'Agents have it. Owners can’t turn it off' },
]

export const availabilityTone = (a: Availability) => (a === 'required' ? 'strong' : a === 'off' ? 'quiet' : undefined)

/** Who decides a setting. */
export type Hold = 'agent' | 'default' | 'locked'

export const HOLDS: Choice<Hold>[] = [
    { value: 'agent', label: 'Left to each agent', hint: 'Owners fill it in themselves' },
    { value: 'default', label: 'Default', hint: 'Owners see it and can change it' },
    { value: 'locked', label: 'Locked', hint: 'Owners can’t change it' },
]

/** One rule as the form edits it: for everyone, or for the agents picked. */
export type PolicyEntered = {
    availability: Availability
    who: 'all' | 'chosen'
    agents: string[]
    settings: Record<string, HeldSetting>
}

const decides = (rule: PolicyRule) => (rule.availability ?? 'available') !== 'available' || Object.keys(rule.settings ?? {}).length > 0
/** Everyone and some agents have rules of their own, which only the API sets up. The form edits the agents' and leaves the other as it is. */
export const hasBoth = (policy: ConnectionPolicy) => decides(policy.all) && (policy.chosen.agents ?? []).length > 0

export function entered(policy: ConnectionPolicy, on: boolean): PolicyEntered {
    const agents = policy.chosen.agents ?? []
    const rule = agents.length > 0 ? policy.chosen : policy.all
    return {
        availability: on ? (rule.availability ?? 'available') : 'off',
        who: agents.length > 0 ? 'chosen' : 'all',
        agents,
        settings: { ...rule.settings },
    }
}

/** The policy to save. What the form didn't show stays as it was. */
export function toPolicy(from: ConnectionPolicy, form: PolicyEntered): ConnectionPolicy {
    const rule = { availability: form.availability === 'off' ? ('available' as const) : form.availability, settings: form.settings }
    if (form.who === 'chosen') return { all: hasBoth(from) ? from.all : {}, chosen: { ...rule, agents: form.agents } }
    return { all: rule, chosen: {} }
}

/** The same policy with another availability, as a list changes it without opening it. */
export const withAvailability = (policy: ConnectionPolicy, availability: Exclude<Availability, 'off'>): ConnectionPolicy =>
    toPolicy(policy, { ...entered(policy, true), availability })

/** Nothing yet, as each type of setting says it. */
const blank = (field: KindField) => (field.type === 'string_list' ? [] : field.type === 'bool' ? false : field.type === 'number' || field.type === 'model' ? null : '')

/** Settings with the held one changed: left to the agents, it has no value here. */
export function hold(settings: Record<string, HeldSetting>, field: KindField, by: Hold, value?: unknown): Record<string, HeldSetting> {
    const next = { ...settings }
    if (by === 'agent') delete next[field.key]
    else next[field.key] = { hold: by, value: value !== undefined ? value : (settings[field.key]?.value ?? field.default ?? blank(field)) }
    return next
}

const count = (n: number) => `${n} agent${n === 1 ? '' : 's'}`

/** What saving does, under the form. */
export function effectText(form: PolicyEntered, covered?: number, gained?: number): string {
    if (form.availability === 'off') return 'No agent can use it from its next turn. Its setup is kept.'
    if (covered === undefined) return 'Agents have it from their next turn.'
    if (covered === 0) return 'Agents that have it use these settings from their next turn.'
    return gained ? `Applies to ${count(covered)} from the next turn. ${gained === covered ? 'All of them are' : gained === 1 ? '1 is' : `${gained} are`} new to it.` : `Applies to ${count(covered)} from the next turn.`
}
