import { read, write } from './remember'
import type { ModelOverride } from '../api/frames'
import { isEffort, type Effort } from './effort'

export type ModelOverridePreferenceKey = {
    userId: string
    agentId: string
    channelId: string
    topicId: string
}

/** What one conversation uses instead of the agent's own: a model, a thinking effort, or both. */
export type ChatChoice = { model?: ModelOverride; effort?: Effort }

const keyFor = ({ userId, agentId, channelId, topicId }: ModelOverridePreferenceKey) =>
    `vizier.chat.model.${[userId, agentId, channelId, topicId].map(encodeURIComponent).join('.')}`

const isModel = (value: unknown): value is ModelOverride => {
    if (!value || typeof value !== 'object') return false
    const choice = value as Partial<ModelOverride>
    return typeof choice.provider === 'string' && typeof choice.model === 'string'
}

/** Browser-local choice for one user and one conversation. `null` follows the agent. */
export function readChatChoice(key: ModelOverridePreferenceKey): ChatChoice | null {
    const value = read<unknown>(keyFor(key), null)
    // Saved before an effort could be chosen: the model alone.
    if (isModel(value)) return { model: { provider: value.provider, model: value.model } }
    if (!value || typeof value !== 'object') return null
    const { model, effort } = value as { model?: unknown; effort?: unknown }
    return tidy({ model: isModel(model) ? model : undefined, effort: isEffort(effort) ? effort : undefined })
}

export function writeChatChoice(key: ModelOverridePreferenceKey, choice: ChatChoice | null) {
    write(keyFor(key), choice && tidy(choice))
}

/** The choice without its empty parts, or `null` when nothing is chosen. */
export function tidy({ model, effort }: ChatChoice): ChatChoice | null {
    return model || effort ? { ...(model ? { model } : {}), ...(effort ? { effort } : {}) } : null
}

/** The optional fields one submitted chat request carries. */
export function chatChoicePayload(choice: ChatChoice | null) {
    return {
        ...(choice?.model ? { model_override: { provider: choice.model.provider, model: choice.model.model } } : {}),
        ...(choice?.effort ? { effort_override: choice.effort } : {}),
    }
}
