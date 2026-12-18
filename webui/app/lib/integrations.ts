import type { IntegrationEvent, IntegrationItem, IntegrationState } from '../api/endpoints/integrations'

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

export type CardState = 'reading' | 'failed' | 'installed' | 'disabled' | 'pairing' | 'needs_attention'
export type ServerState = 'connected' | 'reconnecting' | 'disabled' | 'failed'

/** A channel or addon card's status. */
export function cardState(s: IntegrationState, enabled: boolean): CardState {
    if (!enabled || s.state === 'disabled') return 'disabled'
    if (s.state === 'needs_attention') return 'needs_attention'
    if (s.state === 'failed' || s.state === 'unreachable' || s.state === 'incomplete') return 'failed'
    if (s.state === 'running') return 'reading'
    if (s.state === 'pairing') return 'pairing'
    // Still connecting, or waiting to try again.
    return 'installed'
}

/** An MCP server row's status. */
export function serverState(s: IntegrationState, enabled: boolean): ServerState {
    if (!enabled || s.state === 'disabled') return 'disabled'
    switch (s.state) {
        case 'running':
            return 'connected'
        case 'failed':
        case 'unreachable':
        case 'incomplete':
        case 'needs_attention':
            return 'failed'
        default:
            return 'reconnecting'
    }
}

const ATTENTION_SENTENCES: Record<string, string> = {
    invalid_grant: 'Sign in to Google again to reconnect this account.',
    consent_required: 'Google consent is needed for the services switched on; connect the account again.',
    account_mismatch: 'The Google account no longer matches the connected account; connect it again.',
    client_rejected: 'Google refused the OAuth client id or secret; check them and connect again.',
}

/** The fixed sentence for an attention reason; the server's four codes are closed. */
export function attentionMessage(reason: string | null | undefined): string | undefined {
    if (!reason) return undefined
    return ATTENTION_SENTENCES[reason] ?? 'This integration needs a person to check it.'
}

/** The reason an integration needs a person, from either field the API carries. */
export function attentionReason(item: Pick<IntegrationItem, 'attention' | 'status'>): string | undefined {
    if (item.attention) return item.attention
    return item.status.state === 'needs_attention' ? item.status.reason : undefined
}

/** Whether an OAuth kind's settings hold a grant (the secret is masked, never empty). */
export function hasGrant(settings: Record<string, unknown>): boolean {
    return Boolean(settings.refresh_token || settings.account)
}

/** The line under a status: why it is down, and when it tries again. */
export function stateDetail(s: IntegrationState, now: number = Date.now()): string | undefined {
    if (s.state === 'incomplete') return `needs ${s.missing.join(', ')}`
    if (s.state === 'reconnecting') {
        const left = s.next_retry_at ? Math.max(0, Math.round((new Date(s.next_retry_at).getTime() - now) / 1000)) : null
        return left == null ? s.last_error : `${s.last_error} · retry in ${left}s`
    }
    if (s.state === 'failed' || s.state === 'unreachable') return s.last_error
    if (s.state === 'needs_attention') return attentionMessage(s.reason)
    return undefined
}

export const isDown = (item: IntegrationItem) => ['reconnecting', 'failed', 'unreachable'].includes(item.status.state)

const ACTION_WORDS: Record<IntegrationEvent['action'], string> = {
    created: 'added',
    edited: 'changed',
    enabled: 'switched on',
    disabled: 'switched off',
    deleted: 'deleted',
    unlinked: 'unlinked',
    grant_on: 'let the agent manage its own',
    grant_off: 'stopped the agent managing its own',
}

/** One log line: "added MCP server filesystem", "changed settings token, args of …". */
export function eventText(e: IntegrationEvent): string {
    const what = e.action === 'grant_on' || e.action === 'grant_off' ? `${e.family} integrations` : e.integration_name
    const fields = e.action === 'edited' && e.fields.length ? ` (${e.fields.join(', ')})` : ''
    return `${ACTION_WORDS[e.action]} ${what}${fields}`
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
    ],
    web_browser: [
        { name: 'browser_open', description: 'Open a web address.' },
        { name: 'browser_read', description: 'Read the page and what can be acted on.' },
        { name: 'browser_act', description: 'Click, type, select, press a key or scroll.' },
        { name: 'browser_screenshot', description: 'Take a picture of the page.' },
        { name: 'browser_ask_person', description: 'Ask you to take over, for a sign-in or a human check.' },
    ],
    office: [
        { name: 'office_docx_read_as_md', description: 'Read a Word document as Markdown.' },
        { name: 'office_xlsx_read_as_cells', description: 'Read an Excel workbook as typed cells.' },
        { name: 'office_xlsx_read_as_csv', description: 'Read a sheet as CSV text.' },
        { name: 'office_docx_write_from_md', description: 'Write a Word document from Markdown.' },
        { name: 'office_xlsx_write_from_sheets', description: 'Write an Excel workbook from sheets.' },
    ],
}
