/** Wording for what the whole install allows (Settings › Integrations). */

type UsedBy = { agents: { name: string }[] }
type Switchable = UsedBy & { name: string; family: string; on: boolean }

const count = (n: number) => `${n} agent${n === 1 ? '' : 's'}`

/** "3 agents", "Stopped on 3 agents", "Not in use". */
export function usageText({ agents, on }: UsedBy & { on: boolean }): string {
    if (!agents.length) return 'Not in use'
    return on ? count(agents.length) : `Stopped on ${count(agents.length)}`
}

/** "Atlas", "Atlas and Nova", "Atlas, Nova and Ops", "Atlas, Nova and 7 others": three names at most. */
export function agentNames(agents: { name: string }[]): string {
    const names = agents.map((a) => a.name)
    if (names.length < 2) return names.join('')
    if (names.length === 3) return `${names[0]}, ${names[1]} and ${names[2]}`
    return names.length === 2 ? `${names[0]} and ${names[1]}` : `${names[0]}, ${names[1]} and ${names.length - 2} others`
}

const kept = (n: number) => `${n > 1 ? 'Their setup is kept and comes back' : 'Its setup is kept and comes back'} when you turn it on again.`

export type Question = { title: string; message: string; confirm: string }

/** What to ask before turning something off; nothing to ask when no agent uses it. */
export function turnOffQuestion({ name, family, agents }: Omit<Switchable, 'on'>): Question | null {
    const n = agents.length
    if (!n) return null
    const who = agentNames(agents)
    const effect =
        family === 'channel'
            ? `The ${name} ${n > 1 ? 'bots' : 'bot'} of ${who} ${n > 1 ? 'disconnect' : 'disconnects'} right away.`
            : `${who} ${n > 1 ? 'lose' : 'loses'} the ${name} tools from the next turn.`
    return { title: `Turn off ${name}?`, message: `${effect} ${kept(n)}`, confirm: 'Turn off' }
}

/** The same for something agents have because an administrator requires it. */
export function liftQuestion({ name, agents_covered }: { name: string; agents_covered: number }): Question {
    return {
        title: `Turn off ${name}?`,
        message: `It is required on ${count(agents_covered)}. Turning it off lifts that, and they work on without it from the next turn. Their setup is kept.`,
        confirm: 'Lift and turn off',
    }
}

/** Agents' own servers are a rule rather than a thing, so it asks in other words. */
export function onlyGlobalQuestion({ agents }: UsedBy): Question | null {
    const n = agents.length
    if (!n) return null
    return {
        title: 'Allow only global servers?',
        message: `The servers ${agentNames(agents)} ${n > 1 ? 'have of their own stop' : 'has of its own stop'} from the next turn. Global servers keep working. ${kept(n)}`,
        confirm: 'Allow only global',
    }
}

/** The heading of the list behind a count: "3 agents with Shell". */
export const usageTitle = (n: number, what: string) => `${count(n)} with ${what}`

/** What to ask before deleting a global server, which cannot be undone. */
export function deleteServerQuestion({ name, agents }: UsedBy & { name: string }): Question {
    const n = agents.length
    const effect = n ? `${agentNames(agents)} ${n > 1 ? 'lose' : 'loses'} the ${name} tools from the next turn.` : 'No agent is connected to it.'
    return { title: `Delete ${name}?`, message: `${effect} This can’t be undone.`, confirm: 'Delete server' }
}

export type AddonFilter = 'all' | 'used' | 'off'
type Listed = { id: string; name: string; description: string; on: boolean; agents: unknown[] }

const FILTERS: Record<AddonFilter, (kind: Listed) => boolean> = {
    all: () => true,
    used: (kind) => kind.agents.length > 0,
    off: (kind) => !kind.on,
}

export const filterCount = (kinds: Listed[], filter: AddonFilter) => kinds.filter(FILTERS[filter]).length

/** The ids a filter and a search find, in the name or the description. */
export function findAddons(kinds: Listed[], filter: AddonFilter, query: string): string[] {
    const q = query.trim().toLowerCase()
    return kinds.filter((k) => FILTERS[filter](k) && `${k.name} ${k.description}`.toLowerCase().includes(q)).map((k) => k.id)
}

/** Why a global server can't work: the secrets it refers to that aren't there. */
export function missingSecrets(server: { missing_secrets: string[] }): string | undefined {
    const names = server.missing_secrets
    if (names.length === 0) return undefined
    return names.length === 1 ? `The global secret ${names[0]} doesn’t exist.` : `The global secrets ${names.join(', ')} don’t exist.`
}
