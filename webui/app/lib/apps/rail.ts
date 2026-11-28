// The rail's one list of agents and apps (spec 071). The order only orders: what it names that
// is not visible is ignored, and what it does not name follows in the order given.

export type RailEntry = { kind: 'agent' | 'app'; id: string }

export const railEntryKey = (entry: RailEntry) => `${entry.kind}:${entry.id}`

/** A stored key; a bare id is from before apps, when the rail held only agents. */
const keyOf = (stored: string) => (stored.startsWith('agent:') || stored.startsWith('app:') ? stored : `agent:${stored}`)

export function arrange<T extends RailEntry>(stored: readonly string[], visible: readonly T[]): T[] {
    const rank = new Map<string, number>()
    stored.forEach((s, i) => rank.set(keyOf(s), i))
    const of = (entry: T) => rank.get(railEntryKey(entry)) ?? stored.length
    // A stable sort: the unnamed keep the order they came in.
    return [...visible].sort((a, b) => of(a) - of(b))
}
