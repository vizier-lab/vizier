import type { IconName } from '@vizier/design'
import type { Consequences, HookView, PluginHealth, PluginInstall, PluginReview, PluginSource, PluginTrait, ProgramCheck } from '../api/endpoints/plugins'
import type { Question } from './installIntegrations'

/** Wording for plugins (Settings › Plugins). */

const agents = (n: number) => `${n} agent${n === 1 ? '' : 's'}`
const list = (words: string[]) => (words.length < 2 ? words.join('') : `${words.slice(0, -1).join(', ')} and ${words.at(-1)}`)

/** What a row says of a plugin's health. A healthy one says nothing. */
export function healthFact(health: PluginHealth): { fact?: string; tone?: 'failed' | 'waiting' } {
    switch (health.state) {
        case 'off':
            return { fact: 'Off' }
        case 'ready':
            return {}
        case 'preparing':
            return { fact: 'Being prepared', tone: 'waiting' }
        case 'starting':
            return { fact: 'Starting', tone: 'waiting' }
        case 'restarting':
            return { fact: 'Starting again', tone: 'waiting' }
        case 'waiting':
            return { fact: 'Waiting', tone: 'waiting' }
        case 'unmet':
            return { fact: 'Something is missing', tone: 'failed' }
        case 'failed':
            return { fact: 'Stopped', tone: 'failed' }
    }
}

/** The same in a sentence, for the plugin's page. */
export function healthTrouble(health: PluginHealth): { title: string; detail?: string } | undefined {
    switch (health.state) {
        case 'failed':
            return { title: 'It isn’t running.', detail: health.detail }
        case 'restarting':
            return { title: `It stopped ${health.failures === 1 ? 'once' : `${health.failures} times in a row`}. Vizier starts it again.`, detail: health.detail }
        case 'unmet':
            return { title: `${list(health.programs)} ${health.programs.length === 1 ? 'is' : 'are'} missing on the server.`, detail: 'Install it, and the plugin starts by itself.' }
        case 'waiting':
            return { title: `It is waiting for the plugin ${health.plugin}.`, detail: 'It starts once that one runs.' }
        default:
            return undefined
    }
}

export const HEALTH_STATUS = {
    off: ['stopped', 'Off'],
    preparing: ['starting', 'Being prepared'],
    starting: ['starting', 'Starting'],
    ready: ['live', 'Running'],
    restarting: ['retrying', 'Starting again'],
    failed: ['failed', 'Stopped'],
    unmet: ['failed', 'Something is missing'],
    waiting: ['retrying', 'Waiting for another plugin'],
} as const satisfies Record<PluginHealth['state'], readonly [string, string]>

/** Where it came from, as short as it stays clear. */
export function sourceText(source: PluginSource): string {
    switch (source.kind) {
        case 'git':
        case 'archive':
            return source.url.replace(/^https?:\/\//, '').replace(/\.git$/, '')
        case 'upload':
            return 'An uploaded file'
        case 'folder':
        case 'link':
            return source.path
    }
}

const POINTS: Record<HookView['at'], string> = {
    message: 'messages',
    before_tool: 'tool calls',
    after_tool: 'what tools give back',
    reply: 'replies',
    handover: 'handovers',
}
const POINT_ORDER = Object.keys(POINTS) as HookView['at'][]
const toolsOf = (hooks: HookView[]) => {
    const named = hooks.filter((h) => h.at === 'before_tool' || h.at === 'after_tool')
    if (named.length === 0 || named.some((h) => !h.tools)) return undefined
    return [...new Set(named.flatMap((h) => h.tools ?? []))]
}

export type Fact = { icon: IconName; name: string; detail?: string }

/** What a plugin may do, what reaches furthest first. */
export function asksFor(plugin: { adds: PluginTrait[]; hooks: HookView[]; network?: string[]; model?: string | null }): Fact[] {
    const facts: Fact[] = []
    const { adds, hooks } = plugin
    if (hooks.length > 0) {
        const read = POINT_ORDER.filter((at) => hooks.some((h) => h.at === at)).map((at) => POINTS[at])
        const tools = toolsOf(hooks)
        facts.push({ icon: 'eye', name: `Read ${list(read)}`, detail: tools ? `Of the agents that have it. Only the tools ${list(tools)}` : 'Of the agents that have it' })
        if (hooks.some((h) => !h.after && h.at !== 'handover')) {
            const guards = hooks.some((h) => h.guard)
            facts.push({ icon: 'pencil', name: guards ? 'Change or block them' : 'Change them', detail: guards && hooks.some((h) => h.guard && h.denies_on_failure) ? 'When it fails, the step is blocked' : undefined })
        }
    }
    const model = plugin.model ?? adds.find((t) => t.kind === 'model')?.name
    if (model != null) facts.push({ icon: 'brain', name: 'Ask a model, which costs money', detail: model || undefined })
    const calls = adds.filter((t) => t.kind === 'calls_tool').map((t) => t.name)
    if (calls.length > 0) facts.push({ icon: 'functions', name: `Use ${calls.length === 1 ? 'a tool' : `${calls.length} tools`} of the agent`, detail: list(calls) })
    if (adds.some((t) => t.kind === 'files')) facts.push({ icon: 'attach', name: 'Read files people attach' })
    if (adds.some((t) => t.kind === 'notes')) facts.push({ icon: 'reply', name: 'Tell the agent something' })
    const network = plugin.network ?? adds.filter((t) => t.kind === 'network').map((t) => t.name)
    if (network.length > 0) facts.push({ icon: 'globe', name: 'Use the network', detail: `It says: only ${list(network)}` })
    const abilities = adds.filter((t) => t.kind === 'ability').map((t) => ABILITIES[t.name] ?? t.name)
    if (abilities.length > 0) facts.push({ icon: 'layout', name: 'Work inside the WebUI', detail: `Its pages can ${list(abilities)}` })
    return facts
}

const ABILITIES: Record<string, string> = {
    read_context: 'see which agent and conversation is open',
    read_conversation: 'read the open conversation',
    call_plugin: 'talk to the plugin',
    open_screen: 'open another screen',
    notice: 'show a notice',
    suggest_message: 'put text in the message box',
}

/** What it brings: tools, a chat platform, things in the WebUI. */
export function bringsWith(adds: PluginTrait[], forAgents = true): Fact[] {
    const facts: Fact[] = []
    const of = (kind: PluginTrait['kind']) => adds.filter((t) => t.kind === kind).map((t) => t.name)
    const tools = of('tool')
    if (tools.length > 0) facts.push({ icon: 'functions', name: tools.length === 1 ? '1 tool' : `${tools.length} tools`, detail: list(tools) })
    else if (forAgents && of('hook').length + of('guard').length === 0) facts.push({ icon: 'functions', name: 'Tools', detail: 'It says which ones once it runs' })
    const guards = of('guard').length
    if (guards > 0) facts.push({ icon: 'shield', name: guards === 1 ? '1 check' : `${guards} checks`, detail: 'They look at what agents do, and can stop it' })
    const hooks = of('hook').length
    if (hooks > 0) facts.push({ icon: 'zap', name: hooks === 1 ? '1 hook' : `${hooks} hooks`, detail: 'They step into what agents do' })
    for (const name of of('channel')) facts.push({ icon: 'chat', name, detail: 'A chat platform' })
    for (const name of of('webui')) facts.push(name === 'look' ? { icon: 'theme', name: 'A look', detail: 'Colors, corners, font and logo' } : { icon: 'layout', name, detail: 'In the WebUI' })
    return facts
}

/** ">=3.8" as people say it; anything longer as its author wrote it. */
export const versions = (wanted: string) => wanted.replace(/^>=\s*([\w.]+)$/, '$1 or newer').replace(/^\^([\w.]+)$/, '$1 or a later one like it')

const PROGRAM_USE = (p: ProgramCheck) => (p.build && p.run ? 'To build and run' : p.build ? 'To build it' : 'Whenever it runs')

/** A program it needs, as the server has it. Before approval only its presence is known. */
export function programFact(p: ProgramCheck, approved = false): { state: 'met' | 'missing' | 'unknown'; name: string; detail: string; fact: string; tone?: 'failed'; command?: string } {
    const missing = p.state === 'missing' || p.state === 'wrong_version'
    const wanted = p.wanted && p.wanted !== '*' ? ` ${versions(p.wanted)}` : ''
    const why = [p.optional && 'Optional', p.why ?? PROGRAM_USE(p), !approved && p.state === 'unchecked' && wanted && 'The version is checked once you approve'].filter(Boolean).join('. ')
    return {
        state: !missing ? 'met' : p.optional ? 'unknown' : 'missing',
        name: `${p.name}${wanted}`,
        detail: why,
        fact: p.state === 'missing' ? 'Missing' : p.state === 'wrong_version' ? `Found ${p.version ?? 'another version'}` : (p.version ?? 'Found'),
        tone: missing && !p.optional ? 'failed' : undefined,
        command: missing ? (p.install ?? undefined) : undefined,
    }
}

/** Why it can't be approved as it is, in the order a person would deal with it. */
export function blockerText(review: Pick<PluginReview, 'blocked_by' | 'programs' | 'needs'>): { title: string; detail: string; again: boolean } | undefined {
    const by = new Set(review.blocked_by)
    if (by.has('system')) return { title: 'It isn’t made for this system.', detail: 'Ask its author whether there is a version for the system Vizier runs on.', again: false }
    if (by.has('vizier')) return { title: 'It isn’t made for this version of Vizier.', detail: 'Look for a newer version of the plugin, or update Vizier.', again: false }
    if (by.has('builds_not_allowed'))
        return { title: 'It has to be built, and this server doesn’t allow that.', detail: 'Ask its author for a prebuilt archive, or allow builds in the server’s configuration.', again: false }
    if (by.has('programs')) {
        const names = review.programs.filter((p) => !p.optional && (p.state === 'missing' || p.state === 'wrong_version')).map((p) => p.name)
        return { title: `${list(names)} ${names.length === 1 ? 'is' : 'are'} missing.`, detail: `Install ${names.length === 1 ? 'it' : 'them'} on the server, then check again.`, again: true }
    }
    if (by.has('plugins')) return { title: 'It needs a plugin that isn’t installed.', detail: 'Review that one first, then come back here.', again: true }
    return undefined
}

export const STEPS = ['Source', 'Review', 'Build', 'Finish'] as const

/** Which step an install is at, and whether it went wrong there. */
export function stepOf(install?: Pick<PluginInstall, 'state' | 'review'>): number {
    if (!install) return 0
    if (install.state === 'fetching' || install.state === 'review') return 1
    if (install.state === 'ready') return 3
    return install.review && install.state !== 'cancelled' ? 2 : 1
}

export const isRunning = (install: Pick<PluginInstall, 'state'>) => install.state === 'fetching' || install.state === 'building' || install.state === 'checking'

/** What to ask before a change that reaches further than the plugin itself. */
export function consequenceQuestion(name: string, what: 'off' | 'remove', by: Consequences): Question {
    const says: string[] = []
    if (by.lifts_policy) says.push(`Agents have it because an administrator decided so. ${what === 'off' ? 'Turning it off' : 'Removing it'} lifts that.`)
    if (by.agents > 0) says.push(`${agents(by.agents)} ${by.agents === 1 ? 'loses' : 'lose'} it from the next turn.`)
    if (by.turns_off.length > 0) says.push(`${list(by.turns_off)} can’t work without it and ${by.turns_off.length === 1 ? 'is' : 'are'} turned off with it.`)
    if (by.goes_on_without.length > 0) says.push(`${list(by.goes_on_without)} ${by.goes_on_without.length === 1 ? 'goes' : 'go'} on without it.`)
    says.push(what === 'off' ? 'Its settings are kept.' : 'Its files are deleted. Agents’ settings are kept in case you install it again.')
    return {
        title: `${what === 'off' ? 'Turn off' : 'Remove'} ${name}?`,
        message: says.join(' '),
        confirm: what === 'off' ? (by.lifts_policy ? 'Lift and turn off' : 'Turn off') : by.lifts_policy ? 'Lift and remove' : 'Remove',
    }
}

/** The address a person typed, as a source; or what is wrong with it. */
export function gitSource(entered: { url: string; reference: string; subfolder: string; secret: string }): PluginSource {
    const some = (text: string) => text.trim() || undefined
    return { kind: 'git', url: entered.url.trim(), reference: some(entered.reference), subfolder: some(entered.subfolder), secret: some(entered.secret) }
}
