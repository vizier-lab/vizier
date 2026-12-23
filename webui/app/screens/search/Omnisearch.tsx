import { Icon, Kbd, Picker, PickerAction, SearchDialog, Segment, Sigil, type PickerSection } from '@vizier/design'
import { nanoid } from 'nanoid'
import { useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from 'react'
import { useNavigate } from 'react-router'
import { transport } from '../../api/transport'
import { allows } from '../../lib/access'
import { useAddons } from '../../lib/clientTools/addons'
import { COMPUTER_ADDON } from '../../lib/clientTools/computer'
import { assetSrc } from '../../lib/fileUrls'
import { showKeys } from '../../lib/shortcuts/keys'
import { useMobile } from '../../lib/useMobile'
import { useAction, useActions } from '../../stores/actions'
import { useAgents } from '../../stores/agents'
import { useApps } from '../../stores/apps'
import { useCompanion } from '../../stores/companion'
import { useOmnisearch, type Picking } from '../../stores/omnisearch'
import { useSession } from '../../stores/session'
import { keysOf, useShortcuts } from '../../stores/shortcuts'
import { openImport } from '../agents/openImport'
import { commandGroups, type Command } from './commands'
import { agentHits } from './localSources'
import { suggest, wordsOf } from './match'
import { pageHits } from './pages'
import { recentPlaces, SHOWN } from './recent'
import { RowView, rowHeight, type RowContext } from './rows'
import { CHIPS, chipCounts, emptyGroups, nextChip, SERVER_KINDS, typedGroups, type Filter, type Group, type Row } from './results'
import { targetHref } from './targets'
import { useServerSearch } from './useServerSearch'

const CHIP_LABEL: Record<(typeof CHIPS)[number], string> = { all: 'All', chats: 'Chats', memory: 'Memory', artifacts: 'Artifacts', pages: 'Pages' }

type Mode = 'search' | 'commands' | 'pick'

const PICKING: Record<Picking, string> = { chat: 'New chat with', companion: 'Open Companion with' }

/** The search box, over whatever page is on screen. `agentId` is the agent that page is about. */
export function Omnisearch({ agentId }: { agentId?: string }) {
    const open = useOmnisearch((s) => s.open)
    const setOpen = useOmnisearch((s) => s.setOpen)
    const picking = useOmnisearch((s) => s.picking)
    const can = useSession((s) => s.can)
    const mobile = useMobile()
    const navigate = useNavigate()
    // Outside the box, which has closed by the time a file is chosen.
    const file = useRef<HTMLInputElement>(null)
    useAction('import-agent', can('agents:create') && { run: () => file.current?.click() })
    return (
        <>
            <SearchDialog open={open} onOpenChange={setOpen} label="Search" sheet={mobile}>
                {/* Choosing an agent is an opening of its own, whichever way it was asked for. */}
                <Panel key={picking ?? 'search'} agentId={agentId} picking={picking} mobile={mobile} close={() => setOpen(false)} />
            </SearchDialog>
            <input
                ref={file}
                type="file"
                hidden
                accept=".vz,.Vizierfile,Vizierfile"
                onChange={(e) => {
                    const chosen = e.target.files?.[0]
                    e.target.value = ''
                    if (chosen) void openImport(chosen, navigate)
                }}
            />
        </>
    )
}

/** One opening of the search: it starts empty, and narrowed to the agent it was opened in. */
function Panel({ agentId, picking, mobile, close }: { agentId?: string; picking: Picking | null; mobile: boolean; close: () => void }) {
    const navigate = useNavigate()
    const agents = useAgents((s) => s.agents)
    const health = useAgents((s) => s.health)
    const apps = useApps((s) => s.apps)
    const userId = useSession((s) => s.user?.user_id)
    const can = useSession((s) => s.can)
    const addons = useAddons((s) => s.byAgent)
    const offer = useActions()
    const changedKeys = useShortcuts((s) => s.changed)

    const [query, setQuery] = useState('')
    const [mode, setMode] = useState<Mode>(picking ? 'pick' : 'search')
    const [filter, setFilter] = useState<Filter>('all')
    const [scoped, setScoped] = useState(!!agentId)
    const recent = useMemo(() => (userId ? recentPlaces(userId) : []), [userId])

    const current = agents.find((a) => a.agent_id === agentId)
    const currentName = current?.name ?? agentId
    const words = useMemo(() => wordsOf(query), [query])
    const typed = words.length > 0 || filter !== 'all'

    const server = useServerSearch({ open: mode === 'search', q: query, agent: scoped ? agentId : undefined, filter })

    const everyAgent = useMemo(
        () => agentHits(agents, { words, current: agentId, health, recent }),
        [agents, words, agentId, health, recent]
    )
    const pages = useMemo(() => {
        if (!words.length && filter !== 'pages') return []
        const desktop = transport.authMode !== 'http'
        return pageHits(words, { can, desktop }, scoped ? agents.filter((a) => a.agent_id === agentId) : agents)
    }, [words, filter, can, scoped, agents, agentId])

    const answers = filter === 'all' ? server.grouped : server.filtered
    const counts = chipCounts(server.answered ? server.grouped : undefined, pages)
    const chips = mode === 'search' && typed

    const groups: Group[] = useMemo(() => {
        const row = (command: Command): Row => ({ type: 'command', key: `command:${command.id}`, command })
        if (mode === 'commands') return commandGroups(words, offer, currentName).map((g) => ({ label: g.label, rows: g.commands.map(row) }))
        if (picking) {
            const pickable = everyAgent.filter((h) => allows(h.agent, 'chat') && (picking === 'chat' || addons[h.agent.agent_id]?.has(COMPUTER_ADDON)))
            if (!pickable.length) return []
            return [{ label: PICKING[picking], rows: pickable.map((hit): Row => ({ type: 'agent', key: `agent:${hit.agent.agent_id}`, hit })) }]
        }
        if (!typed) return emptyGroups(recent.slice(0, SHOWN), everyAgent)
        return typedGroups({ filter, answers: answers ?? {}, agents: everyAgent, pages })
    }, [mode, picking, words, offer, currentName, addons, everyAgent, typed, recent, filter, answers, pages])

    const searching = mode === 'search' && server.pending && !answers
    const sections = useMemo(() => {
        const list: PickerSection<Row>[] = groups.map((g) => ({
            label: <Label text={g.label} count={g.count} />,
            items: g.rows,
            note: mode === 'search' && server.indexing && g.label === 'Chats' ? 'Older messages are still being added.' : undefined,
        }))
        if (mode === 'search' && server.indexing && typed && !groups.some((g) => g.label === 'Chats') && SERVER_KINDS[filter].includes('messages'))
            list.unshift({ label: <Label text="Chats" />, items: [], note: 'Older messages are still being added.' })
        if (searching)
            list.push({ label: <span className="type-small text-faint normal-case">Searching chats, memory and artifacts…</span>, items: [], loading: true })
        return list
    }, [groups, mode, server.indexing, typed, filter, searching])

    const images = useMemo(() => Object.fromEntries(agents.map((a) => [a.agent_id, a.avatar_url])), [agents])
    const keys = (id: Command['id']) => {
        const set = keysOf(id, changedKeys)
        return set && showKeys(set)
    }
    const context: RowContext = { words, scoped, images, keys: mobile ? undefined : keys }

    const go = (href: string | undefined, state?: unknown) => {
        if (!href) return
        close()
        navigate(href, state ? { state } : undefined)
    }
    const newChat = (id: string) => go(`/${id}/chat/${nanoid(10)}`)
    const pick = (id: string) => {
        if (picking === 'chat') return newChat(id)
        close()
        void useCompanion.getState().open(id, nanoid(10))
    }
    const select = (row: Row) => {
        switch (row.type) {
            case 'result': {
                const at = row.result.target.params.at ? row.result.at : undefined
                return go(targetHref(row.result.target, apps), at ? { at } : undefined)
            }
            case 'agent':
                return picking ? pick(row.hit.agent.agent_id) : go(`/${row.hit.agent.agent_id}/chat`)
            case 'page':
                return go(row.page.href)
            case 'recent':
                return go(row.place.href)
            case 'command':
                // First, since a command may open the search again to ask for an agent.
                close()
                return row.command.run()
            case 'more':
                return setFilter(row.filter)
        }
    }

    const type = (value: string) => {
        if (mode === 'search' && !query && value.startsWith('>')) {
            setMode('commands')
            setFilter('all')
            return setQuery(value.slice(1).trimStart())
        }
        if (!value.trim()) setFilter('all')
        setQuery(value)
    }
    const onKey = (e: KeyboardEvent<HTMLInputElement>) => {
        if (e.key === 'Tab' && chips) {
            e.preventDefault()
            setFilter(nextChip(filter, e.shiftKey ? -1 : 1, counts))
        } else if (e.key === 'Backspace' && !query) {
            if (picking) useOmnisearch.getState().setOpen(true)
            else if (mode !== 'search') setMode('search')
            else if (filter !== 'all') setFilter('all')
            else if (scoped) setScoped(false)
            else return
            e.preventDefault()
        }
    }

    const found = groups.reduce((n, g) => n + (g.count ?? g.rows.length), 0)
    const total = chips && server.answered ? String(filter === 'all' ? found : (groups[0]?.count ?? 0)) : undefined

    const unanswered = SERVER_KINDS[filter].length === 1 ? CHIP_LABEL[filter as (typeof CHIPS)[number]] ?? filter : 'Chats, memory and artifacts'
    const names = [...agents.map((a) => a.name), ...pages.map((p) => p.title)]

    let empty: ReactNode
    if (mode === 'commands') empty = `No command matches “${query.trim()}”`
    else if (picking === 'companion' && !words.length) empty = 'No agent has Companion yet. Add it on an agent’s Connections page, under Addons.'
    else if (picking) empty = `No agent matches “${query.trim()}”`
    else if (words.length && Array.from(query.trim()).length < 2) empty = 'Keep typing to search.'
    else if (words.length && server.answered) {
        const spelling = suggest(query.trim(), names)
        empty = (
            <>
                <span className="text-fg">
                    Nothing{scoped ? ` in ${currentName}` : ''} for “{query.trim()}”
                </span>
                <span>
                    {spelling && (
                        <>
                            Try{' '}
                            <button type="button" className="font-semibold text-fg" onClick={() => setQuery(spelling)}>
                                {spelling}
                            </button>
                            {scoped ? ', or ' : '.'}
                        </>
                    )}
                    {scoped && (
                        <button type="button" className="underline" onClick={() => setScoped(false)}>
                            search every agent
                        </button>
                    )}
                </span>
            </>
        )
    }

    const chip =
        mode === 'commands' || picking ? (
            <span className="flex h-24 shrink-0 items-center rounded-sm bg-raised px-8 type-mono-xs text-muted">&gt;</span>
        ) : scoped && agentId ? (
            <span className="flex h-24 shrink-0 items-center gap-6 rounded-sm bg-raised pr-8 pl-4 type-small-medium text-fg">
                <Sigil agentId={agentId} size="xs" image={assetSrc(current?.avatar_url)} />
                {currentName}
            </span>
        ) : null

    const filters = chips
        ? CHIPS.map((c) => (
              <Segment key={c} selected={filter === c} count={c === 'all' ? undefined : counts[c]} disabled={c !== 'all' && counts[c] === 0} onClick={() => setFilter(c)}>
                  {CHIP_LABEL[c]}
              </Segment>
          ))
        : undefined

    const footer =
        !mobile && mode === 'search' ? (
            <span className="flex w-full min-w-0 items-center justify-between gap-12">
                {current && allows(current, 'chat') ? (
                    <PickerAction icon="plus" onClick={() => newChat(current.agent_id)}>
                        New chat with {current.name}
                    </PickerAction>
                ) : (
                    <span />
                )}
                <span className="flex shrink-0 items-center gap-12 type-small text-faint">
                    {chips && <Hint keys="tab">filter</Hint>}
                    <Hint keys=">">commands</Hint>
                    {scoped && <Hint keys="⌫">all agents</Hint>}
                </span>
            </span>
        ) : undefined

    return (
        <Picker<Row>
            fill
            label="Results"
            keepSelection
            filters={filters}
            sections={sections}
            getKey={(row) => row.key}
            itemHeight={(row) => rowHeight(row, mobile)}
            renderItem={(row) => <RowView row={row} context={context} />}
            onSelect={select}
            onFieldKeyDown={onKey}
            onEndReached={filter === 'all' ? undefined : server.loadMore}
            loading={server.loadingMore}
            empty={empty}
            footer={footer}
            remainder={
                mode === 'search' && server.failed ? (
                    <span role="alert" className="flex flex-wrap items-center gap-6">
                        <Icon name="alert" size={13} tone="faint" />
                        {unanswered} couldn’t be searched: the server didn’t answer.
                        <button type="button" className="font-semibold text-fg" onClick={server.retry}>
                            Try again
                        </button>
                    </span>
                ) : undefined
            }
            search={{
                value: query,
                onChange: type,
                placeholder: mode === 'commands' ? 'Run a command' : mode === 'pick' ? 'Choose an agent' : scoped ? `Search in ${currentName}` : 'Search every agent',
                mode: 'server',
                prefix: chip,
                total,
                autoFocus: true,
                suffix: mobile ? <PickerAction onClick={close}>Cancel</PickerAction> : undefined,
            }}
        />
    )
}

function Label({ text, count }: { text: string; count?: number }) {
    return (
        <span className="flex w-full justify-between">
            <span>{text}</span>
            {count !== undefined && <span className="type-mono-xs text-faint">{count}</span>}
        </span>
    )
}

function Hint({ keys, children }: { keys: string; children: ReactNode }) {
    return (
        <span className="flex items-center gap-6">
            <Kbd>{keys}</Kbd>
            {children}
        </span>
    )
}
