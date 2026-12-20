import type { SearchGroup, SearchKind, SearchResponse, SearchResult } from '../../api/endpoints/search'
import type { Command } from './commands'
import type { AgentHit } from './localSources'
import type { PageHit } from './pages'
import type { RecentPlace } from './recent'

/** The kinds with a chip, in the chips' order. */
export const CHIPS = ['all', 'chats', 'memory', 'artifacts', 'pages'] as const

/** What the list is narrowed to. The kinds without a chip are reached by their "Show all" row. */
export type Filter = (typeof CHIPS)[number] | 'skills' | 'functions' | 'schedules' | 'triggers' | 'connections' | 'agents'

/** The server's kinds behind a filter; none for the lists the page already knows. */
export const SERVER_KINDS: Record<Filter, SearchKind[]> = {
    all: [],
    chats: ['chats', 'messages'],
    memory: ['memory'],
    artifacts: ['artifacts'],
    pages: [],
    skills: ['skills'],
    functions: ['functions'],
    schedules: ['schedules'],
    triggers: ['triggers'],
    connections: ['connections'],
    agents: [],
}

/** Rows a group shows before "Show all". */
const CUT = 3

export type Row =
    | { type: 'result'; key: string; result: SearchResult }
    | { type: 'agent'; key: string; hit: AgentHit }
    | { type: 'page'; key: string; page: PageHit }
    | { type: 'recent'; key: string; place: RecentPlace }
    | { type: 'command'; key: string; command: Command }
    | { type: 'more'; key: string; filter: Filter; total: number }

export type Group = { label: string; count?: number; rows: Row[] }

/** The server's answer by kind. */
export type Answers = Partial<Record<SearchKind, SearchGroup>>

export const byKind = (response: SearchResponse | undefined): Answers =>
    Object.fromEntries((response?.groups ?? []).map((g) => [g.kind, g]))

const resultRow = (result: SearchResult): Row => ({ type: 'result', key: `${result.kind}:${result.agent.id}:${result.id}`, result })
const agentRow = (hit: AgentHit): Row => ({ type: 'agent', key: `agent:${hit.agent.agent_id}`, hit })
const pageRow = (page: PageHit): Row => ({ type: 'page', key: `page:${page.href}`, page })

/** Chat titles and messages are one group, titles first. */
const SERVER_GROUPS: { filter: Filter; label: string; kinds: SearchKind[] }[] = [
    { filter: 'chats', label: 'Chats', kinds: ['chats', 'messages'] },
    { filter: 'memory', label: 'Memory', kinds: ['memory'] },
    { filter: 'artifacts', label: 'Artifacts', kinds: ['artifacts'] },
    { filter: 'skills', label: 'Skills', kinds: ['skills'] },
    { filter: 'functions', label: 'Functions', kinds: ['functions'] },
    { filter: 'schedules', label: 'Schedules', kinds: ['schedules'] },
    { filter: 'triggers', label: 'Triggers', kinds: ['triggers'] },
    { filter: 'connections', label: 'Connections', kinds: ['connections'] },
]

const total = (answers: Answers, kinds: SearchKind[]) => kinds.reduce((n, k) => n + (answers[k]?.total ?? 0), 0)

/** A kind's rows. Messages wait until every chat title has been paged in, so they stay below. */
function listed(answers: Answers, kinds: SearchKind[]): SearchResult[] {
    const out: SearchResult[] = []
    for (const kind of kinds) {
        out.push(...(answers[kind]?.results ?? []))
        if (answers[kind]?.next) break
    }
    return out
}

/** The list once words are typed: everything cut short, or one kind in full. */
export function typedGroups(options: { filter: Filter; answers: Answers; agents: AgentHit[]; pages: PageHit[] }): Group[] {
    const { filter, answers, agents, pages } = options
    const all = filter === 'all'
    const groups: Group[] = []
    const add = (of: Filter, label: string, rows: Row[], count: number) => {
        if (!rows.length || !(all || filter === of)) return
        const cut = all ? rows.slice(0, CUT) : rows
        if (all && count > cut.length) cut.push({ type: 'more', key: `more:${of}`, filter: of, total: count })
        groups.push({ label, count, rows: cut })
    }
    for (const g of SERVER_GROUPS) add(g.filter, g.label, listed(answers, g.kinds).map(resultRow), total(answers, g.kinds))
    add('pages', 'Pages', pages.map(pageRow), pages.length)
    add('agents', 'Agents', agents.map(agentRow), agents.length)
    return groups
}

/** The chips' counts; `undefined` while a count isn't known. */
export function chipCounts(answers: Answers | undefined, pages: PageHit[]): Partial<Record<Filter, number>> {
    return {
        chats: answers && total(answers, SERVER_KINDS.chats),
        memory: answers && total(answers, SERVER_KINDS.memory),
        artifacts: answers && total(answers, SERVER_KINDS.artifacts),
        pages: pages.length,
    }
}

/** The next chip Tab (or Shift Tab) moves to, skipping the empty ones. */
export function nextChip(filter: Filter, step: 1 | -1, counts: Partial<Record<Filter, number>>): Filter {
    const open = CHIPS.filter((c) => c === 'all' || counts[c] !== 0)
    const at = open.indexOf(filter as (typeof CHIPS)[number])
    return open[(Math.max(at, 0) + step + open.length) % open.length]
}

/** With nothing typed: where the person was, then the agents. */
export function emptyGroups(recent: RecentPlace[], agents: AgentHit[]): Group[] {
    return [
        { label: 'Recent', rows: recent.map((place): Row => ({ type: 'recent', key: `recent:${place.href}`, place })) },
        { label: 'Agents', count: agents.length, rows: agents.map(agentRow) },
    ].filter((g) => g.rows.length)
}
