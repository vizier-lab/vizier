import { HighlightMatch, Icon, ListItem, Sigil, type IconName } from '@vizier/design'
import type { SearchKind, SearchResult } from '../../api/endpoints/search'
import { sidebarTime } from '../../lib/conversations'
import { assetSrc } from '../../lib/fileUrls'
import { bytes } from '../../lib/format'
import type { ActionId } from '../../lib/shortcuts/actions'
import { ranges } from './match'
import type { RecentKind } from './recent'
import type { Row } from './results'

const KIND_ICON: Record<SearchKind, IconName> = {
    chats: 'chat',
    messages: 'chat',
    memory: 'memory',
    artifacts: 'file',
    skills: 'skills',
    functions: 'functions',
    schedules: 'calendar',
    triggers: 'radio',
    connections: 'connections',
}

const RECENT: Record<RecentKind, { icon: IconName; label?: string }> = {
    chat: { icon: 'chat' },
    memory: { icon: 'memory', label: 'Memory' },
    artifact: { icon: 'file', label: 'Artifacts' },
    page: { icon: 'settings' },
}

const FAMILY = { channel: 'Channel', addon: 'Addon', mcp: 'MCP' } as const

/** A phone's rows are taller, so each is at least a finger's width. */
export function rowHeight(row: Row, phone: boolean): number {
    if (row.type === 'result' && row.result.excerpt) return phone ? 60 : 52
    if (row.type === 'more') return phone ? 44 : 34
    return phone ? 52 : 40
}

export type RowContext = {
    /** The words typed, to show bold where the server didn't say. */
    words: string[]
    /** Search is narrowed to one agent, so rows don't name theirs. */
    scoped: boolean
    /** Each agent's picture, for rows of every agent. */
    images: Record<string, string | undefined>
    /** A command's keys, where there is a keyboard to press them on. */
    keys?: (id: ActionId) => string | undefined
}

/** What only this kind shows at the row's end. */
function fact(result: SearchResult): string | undefined {
    const facts = result.facts
    switch (result.kind) {
        case 'artifacts':
            return facts?.size === undefined ? undefined : bytes(facts.size)
        case 'schedules':
            return facts?.next_run ? sidebarTime(facts.next_run) : undefined
        case 'triggers':
            return facts?.needs_person ? 'waiting' : undefined
        case 'connections':
            return facts?.family ? FAMILY[facts.family] : undefined
        case 'skills':
        case 'functions':
            return undefined
        default:
            return result.at ? sidebarTime(result.at) : undefined
    }
}

/** A person's own message says so, where it is the person searching: their WebUI and app chats. */
function excerptOf(result: SearchResult) {
    if (!result.excerpt) return undefined
    const channel = result.target.params.channel ?? ''
    const mine = result.facts?.author === 'person' && (channel.startsWith('http__') || channel.startsWith('app__'))
    const prefix = mine ? 'You: ' : ''
    const shifted = (result.matches ?? []).map(([a, b]): [number, number] => [a + prefix.length, b + prefix.length])
    return { text: prefix + result.excerpt, ranges: shifted }
}

const icon = (name: IconName) => <Icon name={name} size={15} tone="faint" />

function Line({ text, words, marks, extra }: { text: string; words: string[]; marks?: [number, number][]; extra?: string }) {
    return (
        <span className="flex min-w-0 items-baseline gap-8">
            <span className="truncate text-muted">
                <HighlightMatch text={text} ranges={marks ?? ranges(text, words)} />
            </span>
            {extra && <span className="shrink-0 truncate type-small text-faint">{extra}</span>}
        </span>
    )
}

export function RowView({ row, context }: { row: Row; context: RowContext }) {
    const { words, scoped, images, keys } = context
    const face = (id: string) => <Sigil agentId={id} size="xs" image={assetSrc(images[id])} />
    const item = { shape: 'bare', className: 'w-full' } as const

    switch (row.type) {
        case 'result': {
            const { result } = row
            const excerpt = excerptOf(result)
            return (
                <ListItem
                    {...item}
                    leading={scoped ? icon(KIND_ICON[result.kind]) : face(result.agent.id)}
                    title={<Line text={result.title} words={words} marks={excerpt ? [] : result.matches} extra={scoped ? undefined : result.agent.name} />}
                    subtitle={
                        excerpt && (
                            <span className="truncate type-small text-muted">
                                <HighlightMatch text={excerpt.text} ranges={excerpt.ranges} />
                            </span>
                        )
                    }
                    meta={fact(result)}
                />
            )
        }
        case 'agent': {
            const { agent, fact, working } = row.hit
            return (
                <ListItem
                    {...item}
                    leading={face(agent.agent_id)}
                    title={<Line text={agent.name} words={words} extra={agent.agent_id} />}
                    meta={
                        fact && (
                            <span className="flex items-center gap-6">
                                {working && <span aria-hidden className="size-6 rounded-full bg-live" />}
                                {fact}
                            </span>
                        )
                    }
                />
            )
        }
        case 'page':
            return <ListItem {...item} leading={icon(row.page.icon)} title={<Line text={row.page.title} words={words} extra={row.page.place} />} />
        case 'recent': {
            const { place } = row
            const kind = RECENT[place.kind]
            return <ListItem {...item} leading={icon(kind.icon)} title={<Line text={place.title} words={[]} extra={kind.label ?? place.place} />} meta={sidebarTime(place.at)} />
        }
        case 'command':
            return (
                <ListItem {...item} leading={icon(row.command.icon)} title={<Line text={row.command.title} words={words} extra={row.command.detail} />} meta={keys?.(row.command.id)} />
            )
        case 'more':
            return <ListItem {...item} leading={icon('chevron-right')} title={<span className="text-muted">Show all {row.total}</span>} />
    }
}
