// The rail's two sections of agents and apps (spec 072). The order only orders: what it names that
// is not visible is ignored, and what it does not name follows in the order given.

export type RailEntry = { kind: 'agent' | 'app'; id: string }

export const railEntryKey = (entry: RailEntry) => `${entry.kind}:${entry.id}`

/** A kept key as the rail's: an agent is kept by its bare id. */
const keyOf = (stored: string) => (stored.startsWith('agent:') || stored.startsWith('app:') ? stored : `agent:${stored}`)

/** The rail's keys as they are kept: an agent by its bare id, an app as `app:<id>`. A tile that is
 * only proposed has no place yet. */
export const storedKeys = (keys: readonly string[]) =>
    keys.filter((key) => key !== 'app:proposed').map((key) => key.replace(/^agent:/, ''))

/** The kept order split into the rail's two sections: the agents by their id, the apps with their
 * prefix. A tile that is only proposed has no place yet. */
export function splitStored(stored: readonly string[]): { agents: string[]; apps: string[] } {
    const agents: string[] = []
    const apps: string[] = []
    for (const key of stored) {
        if (key.startsWith('app:')) {
            if (key !== 'app:proposed') apps.push(key)
        } else {
            agents.push(key.replace(/^agent:/, ''))
        }
    }
    return { agents, apps }
}

export function arrange<T extends RailEntry>(stored: readonly string[], visible: readonly T[]): T[] {
    const rank = new Map<string, number>()
    stored.forEach((s, i) => rank.set(keyOf(s), i))
    const of = (entry: T) => rank.get(railEntryKey(entry)) ?? stored.length
    // A stable sort: the unnamed keep the order they came in.
    return [...visible].sort((a, b) => of(a) - of(b))
}
