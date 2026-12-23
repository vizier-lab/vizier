import type { AgentGlobalServer, IntegrationEvent, IntegrationItem, IntegrationState } from '../api/endpoints/integrations'

/** Built-in tool categories and addon ids: an MCP server named like one gets `_mcp` after it. */
const TAKEN_CATEGORIES = new Set([
    'memory', 'identity', 'scheduling', 'agents', 'skills', 'files', 'scratchpad', 'web', 'audio', 'media',
    'discord', 'telegram', 'webui', 'shell', 'http', 'office', 'integrations', 'brave_search',
    'searxng',
])

/** The category an MCP server's tools are listed under. */
export function mcpCategory(name: string): string {
    return TAKEN_CATEGORIES.has(name) ? `${name}_mcp` : name
}

export type CardState = 'reading' | 'failed' | 'installed' | 'disabled' | 'pairing' | 'turned-off'
export type ServerState = 'connected' | 'reconnecting' | 'disabled' | 'failed' | 'turned-off'

/** A channel or addon card's status. */
export function cardState(s: IntegrationState, enabled: boolean): CardState {
    if (s.state === 'turned_off') return 'turned-off'
    if (!enabled || s.state === 'disabled') return 'disabled'
    if (s.state === 'failed' || s.state === 'unreachable' || s.state === 'incomplete') return 'failed'
    if (s.state === 'running') return 'reading'
    if (s.state === 'pairing') return 'pairing'
    // Still connecting, or waiting to try again.
    return 'installed'
}

/** An MCP server row's status. */
export function serverState(s: IntegrationState, enabled: boolean): ServerState {
    if (s.state === 'turned_off') return 'turned-off'
    if (!enabled || s.state === 'disabled') return 'disabled'
    switch (s.state) {
        case 'running':
            return 'connected'
        case 'failed':
        case 'unreachable':
        case 'incomplete':
            return 'failed'
        default:
            return 'reconnecting'
    }
}

/** The line under a status: why it is down, and when it tries again. */
export function stateDetail(s: IntegrationState, now: number = Date.now()): string | undefined {
    if (s.state === 'incomplete') return `needs ${s.missing.join(', ')}`
    if (s.state === 'reconnecting') {
        const left = s.next_retry_at ? Math.max(0, Math.round((new Date(s.next_retry_at).getTime() - now) / 1000)) : null
        return left == null ? s.last_error : `${s.last_error} · retry in ${left}s`
    }
    if (s.state === 'failed' || s.state === 'unreachable') return s.last_error
    return undefined
}

/** Where a server stands, in a word or two: how many tools it brings, or why it brings none. */
export function serverStanding(state: ServerState, s?: IntegrationState | null): { fact: string; tone?: 'failed' | 'waiting' } {
    switch (state) {
        case 'turned-off':
            return { fact: 'Turned off by an admin' }
        case 'disabled':
            return { fact: 'Off' }
        case 'failed':
            return { fact: 'Not reachable', tone: 'failed' }
        case 'reconnecting':
            return { fact: 'Connecting', tone: 'waiting' }
        case 'connected': {
            const tools = s?.state === 'running' ? s.tools : undefined
            return { fact: tools == null ? 'Connected' : tools === 1 ? '1 tool' : `${tools} tools` }
        }
    }
}

/** The servers that need a look first, then the ones that work, then the ones that are off; each by name. */
export function serversByTrouble(items: IntegrationItem[]): IntegrationItem[] {
    const rank: ServerState[] = ['failed', 'reconnecting', 'connected', 'disabled', 'turned-off']
    const of = (i: IntegrationItem) => rank.indexOf(serverState(i.status, i.enabled))
    return [...items].sort((a, b) => of(a) - of(b) || a.name.localeCompare(b.name, undefined, { numeric: true }))
}

const ACTION_WORDS: Record<IntegrationEvent['action'], string> = {
    created: 'added',
    edited: 'changed',
    enabled: 'switched on',
    disabled: 'switched off',
    deleted: 'deleted',
    unlinked: 'unlinked',
    connected: 'connected global server',
    disconnected: 'disconnected global server',
    grant_on: 'let the agent manage its own',
    grant_off: 'stopped the agent managing its own',
}

/** One log line: "added MCP server filesystem", "changed settings token, args of …". */
export function eventText(e: IntegrationEvent): string {
    const what = e.action === 'grant_on' || e.action === 'grant_off' ? `${e.family} integrations` : e.integration_name
    const fields = e.action === 'edited' && e.fields.length ? ` (${e.fields.join(', ')})` : ''
    return `${ACTION_WORDS[e.action]} ${what}${fields}`
}

/** What an addon's switch means, under its label. */
export const FIELD_HINTS: Record<string, Record<string, string>> = {
    computer_use: {
        click_and_type: 'Asks once per session. Off: only looks and points.',
        borrow_input: 'For programs that ignore background clicks. Asks once per session.',
    },
}

/** The tools an installed addon adds, until the API reports them itself. */
export const ADDON_TOOLS: Record<string, { name: string; description: string }[]> = {
    brave_search: [
        { name: 'brave_search_web', description: 'Search the web.' },
        { name: 'brave_search_news', description: 'Search recent news.' },
    ],
    searxng: [
        { name: 'searxng_search_web', description: 'Search the web through your SearXNG instance.' },
        { name: 'searxng_search_news', description: 'Search recent news through your SearXNG instance.' },
    ],
    http: [
        { name: 'fetch', description: 'Read a webpage as text.' },
        { name: 'http_client', description: 'Call an HTTP API with any method.' },
    ],
    shell: [{ name: 'shell_exec', description: 'Run a command, starting in the home directory.' }],
    metavizier: [
        { name: 'metavizier_list_agents', description: 'List the agents you can manage.' },
        { name: 'metavizier_get_agent', description: 'Read one agent’s settings.' },
        { name: 'metavizier_list_options', description: 'List the models and integrations there are to choose from.' },
        { name: 'metavizier_create_agent', description: 'Create an agent for you.' },
        { name: 'metavizier_update_agent', description: 'Change an agent’s settings.' },
        { name: 'metavizier_request_deletion', description: 'Ask you to confirm deleting agents.' },
        { name: 'metavizier_confirm_deletion', description: 'Delete the agents you confirmed.' },
        { name: 'metavizier_list_integrations', description: 'List an agent’s integrations.' },
        { name: 'metavizier_add_integration', description: 'Add an integration to an agent.' },
        { name: 'metavizier_update_integration', description: 'Change an integration, or turn it on or off.' },
        { name: 'metavizier_remove_integration', description: 'Remove an integration from an agent.' },
        { name: 'metavizier_connect_global_server', description: 'Connect an agent to a global MCP server, or disconnect it.' },
    ],
    web_browser: [
        { name: 'browser_open', description: 'Open a web address.' },
        { name: 'browser_read', description: 'Read the page and what can be acted on.' },
        { name: 'browser_act', description: 'Click, type, select, press a key or scroll.' },
        { name: 'browser_screenshot', description: 'Take a picture of the page.' },
        { name: 'browser_ask_person', description: 'Ask you to take over, for a sign-in or a human check.' },
    ],
    computer_use: [
        { name: 'computer_look', description: 'Read a window you share, or take a picture of it.' },
        { name: 'computer_point', description: 'Mark a place on your screen.' },
        { name: 'computer_act', description: 'Press, fill in or choose something in the background.' },
        { name: 'computer_input', description: 'Borrow your mouse and keyboard for one step.' },
        { name: 'computer_ask_step', description: 'Ask you to do one step.' },
    ],
    office: [
        { name: 'office_docx_read_as_md', description: 'Read a Word document as Markdown.' },
        { name: 'office_xlsx_read_as_cells', description: 'Read an Excel workbook as typed cells.' },
        { name: 'office_xlsx_read_as_csv', description: 'Read a sheet as CSV text.' },
        { name: 'office_docx_write_from_md', description: 'Write a Word document from Markdown.' },
        { name: 'office_xlsx_write_from_sheets', description: 'Write an Excel workbook from sheets.' },
    ],
}

/** How a global server stands with one agent: the connection's own state once it is connected. */
export function globalServerRow(server: Pick<AgentGlobalServer, 'connected' | 'status' | 'name_taken'>): { state: ServerState; label?: string } {
    if (server.status?.state === 'turned_off') return { state: 'turned-off' }
    if (server.connected) return { state: server.status ? serverState(server.status, true) : 'reconnecting' }
    return { state: 'disabled', label: server.name_taken ? 'Name already in use' : 'Not connected' }
}
