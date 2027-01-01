import type { AgentChange } from '../api/endpoints/agentChanges'
import { longDate } from './format'
import { zoned } from './timezone'

/** Settings whose name in the API is not the one on the agent's Config page. */
const SETTING: Record<string, string> = {
    system_prompt: 'system prompt',
    max_tokens: 'max output',
    silent_read_initiative_chance: 'silent read chance',
    reflection_enabled: 'learning from chats',
    dream_enabled: 'dreams',
    effort: 'thinking effort',
    'activities.learning': 'learning model',
    'activities.scheduled': 'scheduled task model',
    'activities.triggers': 'trigger model',
    'activities.review': 'action review model',
    'tools.timeout': 'tool timeout',
    'tools.tts': 'text-to-speech',
    'tools.tts_settings': 'text-to-speech settings',
    'tools.stt': 'speech-to-text',
    'tools.stt_settings': 'speech-to-text settings',
    'tools.http_client': 'HTTP requests',
    'tools.fetch': 'reading web pages',
}

const settingName = (field: string) => SETTING[field] ?? field.replace(/^tools\./, '').replaceAll('_', ' ')

/** More than this many settings are counted, not listed. */
const LISTED = 3

/** "model", "model and provider", "name, model and 4 more". */
function listed(fields: string[]): string {
    const names = fields.map(settingName)
    const shown = names.length > LISTED ? [...names.slice(0, LISTED - 1), `${names.length - LISTED + 1} more`] : names
    return shown.length < 2 ? shown.join('') : `${shown.slice(0, -1).join(', ')} and ${shown.at(-1)}`
}

const capital = (text: string) => text.charAt(0).toUpperCase() + text.slice(1)

function what(change: AgentChange): string {
    const integration = change.target || 'An integration'
    switch (change.action) {
        case 'created':
            return 'Created'
        case 'deleted':
            return 'Deleted'
        case 'integration_added':
            return `${integration} added`
        case 'integration_edited':
            return `${integration} changed`
        case 'integration_removed':
            return `${integration} removed`
        case 'edited':
            return `${capital(change.fields.length ? listed(change.fields) : 'settings')} changed`
    }
}

/** "Model and provider changed by Steward, asked by you". `me` is the reader's username. */
export function changeText(change: AgentChange, me: string | undefined): string {
    const asker = change.asked_by_name === me ? 'you' : change.asked_by_name
    return `${what(change)} by ${change.via_agent_name}, asked by ${asker}`
}

/** The changes by the day they were made, keeping their order: "Today", "Yesterday", "13 December". */
export function changesByDay(changes: AgentChange[], now: Date = new Date()): { title: string; items: AgentChange[] }[] {
    const day = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime()
    const groups = new Map<string, AgentChange[]>()
    for (const change of changes) {
        const ago = Math.round((day(zoned(now)) - day(zoned(change.at))) / 86_400_000)
        const title = ago <= 0 ? 'Today' : ago === 1 ? 'Yesterday' : longDate(change.at, now)
        groups.set(title, [...(groups.get(title) ?? []), change])
    }
    return [...groups].map(([title, items]) => ({ title, items }))
}

type Named = { agent_id: string; name: string }

/**
 * The agents to filter by: the ones the reader can see, the ones only the record still knows, and
 * the one the address asks for even when nothing names it.
 */
export function filterOptions(agents: Named[], changes: AgentChange[], selected: string | null): { value: string; label: string }[] {
    const names = new Map<string, string>()
    // Newest first, so the first name met for a gone agent is its last one.
    for (const c of changes) {
        if (names.has(c.agent_id)) continue
        names.set(c.agent_id, c.agent_exists ? c.agent_name : `${c.agent_name} (deleted)`)
    }
    for (const a of agents) names.set(a.agent_id, a.name)
    if (selected && !names.has(selected)) names.set(selected, selected)
    const options = [...names].map(([value, label]) => ({ value, label }))
    return [{ value: '', label: 'All agents' }, ...options.sort((a, b) => a.label.localeCompare(b.label))]
}
