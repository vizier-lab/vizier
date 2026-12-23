// The WebUI's own client tools, registered through the same API an extension uses.
// Imported once, for its side effect, from `root.tsx`.
//
// The WebUI declares the `interface` tools, which change how it looks. Generative UI is the
// built-in `ui_render`; the two `ui` tools at the end are the ones it replaced, kept
// `declare: false` so the pages they saved still draw, with their state. Tracked for removal
// with the other legacy shims (#82).

import { isDesktop } from '../../api/transport'
import { ClientCallChip } from '../../screens/chat/ClientCalls'
import { BrowserTurnCard } from '../../screens/chat/client/BrowserTurnCard'
import { ComputerRequestCard } from '../../screens/chat/client/ComputerRequestCard'
import { GenerativeUi } from '../../screens/chat/client/GenerativeUi'
import { InteractivePage } from '../../screens/chat/client/InteractivePage'
import { useAgents } from '../../stores/agents'
import { isIsland } from '../../stores/companion'
import { useTurns } from '../../stores/turns'
import { registerClientCategory, registerClientTool } from '../clientTools'
import { loadAddons } from './addons'
import { BROWSER_CATEGORY, browserTools } from './browser'
import { COMPUTER_CATEGORY, computerRequest, recordedComputerTools } from './computer'
import { INTERFACE_CATEGORY, INTERFACE_TOOLS } from './interface'

registerClientCategory(INTERFACE_CATEGORY)
for (const tool of INTERFACE_TOOLS) registerClientTool(tool)

// The agent's browser, which only the desktop app has: its tools are declared nowhere else. The
// registrations also draw the recorded pages on other devices of the same conversation.
for (const tool of browserTools({
    render: (_call, ctx, group) => (group ? <BrowserTurnCard agentId={ctx.agentId} topicId={ctx.topicId} group={group} /> : null),
}))
    registerClientTool({ ...tool, declare: isDesktop })
registerClientCategory(BROWSER_CATEGORY)

// The person's own screen. A chat can only ask for it; the island offers the rest on its own
// conversation (`screens/companion`).
for (const tool of recordedComputerTools()) registerClientTool(tool)
registerClientTool(
    computerRequest({
        declare: isDesktop && !isIsland,
        render: (call, ctx) => <ComputerRequestCard call={call} ctx={ctx} />,
    })
)
registerClientCategory(COMPUTER_CATEGORY)

if (isDesktop) {
    const load = (agents: { agent_id: string }[]) => void loadAddons(agents.map((a) => a.agent_id))
    load(useAgents.getState().agents)
    useAgents.subscribe((state, before) => {
        if (state.agents !== before.agents) load(state.agents)
    })
    // An agent may add or remove the addon itself, during a turn.
    useTurns.subscribe((state, before) => {
        for (const [key, topic] of Object.entries(state.topics)) {
            if (topic.phase === 'idle' && (before.topics[key]?.phase ?? 'idle') !== 'idle') void loadAddons([key.split('/')[0]])
        }
    })
}

const retired = (name: string) => () => {
    throw new Error(`${name} was replaced by the built-in ui_render tool; see its guide.`)
}

// The json-render tool of spec 026 (`ui_render` as a client tool, `ui` + `render`).
registerClientTool({
    declare: false,
    definition: {
        name: 'render',
        category: 'ui',
        description: 'Retired: use the built-in ui_render.',
        input_schema: { type: 'object' },
    },
    handle: retired('ui_render (client)'),
    render: (call, ctx) => (call.outcome?.status === 'error' ? <ClientCallChip call={call} /> : <GenerativeUi call={call} ctx={ctx} />),
    renderAfterTurn: true,
    latestPerTurn: true,
})

// The hand-written-HTML tool before it.
registerClientTool({
    declare: false,
    definition: {
        name: 'render_interactive_ui',
        category: 'ui',
        description: 'Retired: use the built-in ui_render.',
        input_schema: { type: 'object' },
    },
    handle: retired('render_interactive_ui'),
    render: (call, ctx) => (call.outcome?.status === 'error' ? <ClientCallChip call={call} /> : <InteractivePage call={call} ctx={ctx} />),
    renderAfterTurn: true,
    latestPerTurn: true,
})
