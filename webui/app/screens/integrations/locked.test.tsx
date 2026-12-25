import type { ReactNode } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import type { Agent } from '../../api/endpoints/agents'
import type { IntegrationItem, Kind } from '../../api/endpoints/integrations'
import { useAgents } from '../../stores/agents'
import { AgentSecretsProvider } from '../secrets/SecretsProvider'
import { AddonForm } from './AddonForm'
import { ServerFields, serverEntered } from './ServerForm'

const LOCKED = 'which your role can’t manage'

/** As someone sees it who manages the agent's connections but not its secrets. */
const render = (form: ReactNode) => {
    useAgents.setState({ agents: [{ agent_id: 'nova', name: 'Nova' } as Agent] })
    return renderToStaticMarkup(<AgentSecretsProvider agentId="nova">{form}</AgentSecretsProvider>)
}

describe('a form whose connection uses a secret this person can’t manage', () => {
    const server = (transport: 'http' | 'local', settings: Record<string, unknown>) =>
        render(<ServerFields fixed value={serverEntered({ transport, ...settings }, transport)} onChange={() => {}} />)

    it('locks where a remote server sends it', () => {
        const uri = 'https://example.com/mcp'
        const locked = server('http', { uri, headers: { Authorization: 'Bearer ${secret:TOKEN}' } })
        expect(locked).toContain(LOCKED)
        expect(locked).toMatch(/<input[^>]*readOnly=""[^>]*value="https:\/\/example.com\/mcp"/i)
        expect(server('http', { uri, headers: { Authorization: '••••a91c' } })).not.toContain(LOCKED)
    })

    it('locks the command a local server runs with it', () => {
        const locked = server('local', { command: 'npx', args: [], env: { TOKEN: '${secret:TOKEN}' } })
        expect(locked).toContain(LOCKED)
        expect(locked).toMatch(/<input[^>]*readOnly=""[^>]*value="npx"/i)
    })

    it('locks an addon’s settings, and still lets it be removed', () => {
        const kind = {
            id: 'searxng',
            name: 'SearXNG',
            description: '',
            fields: [
                { key: 'url', label: 'URL', type: 'text' },
                { key: 'api_key', label: 'API key', type: 'secret' },
            ],
        } as unknown as Kind
        const form = (api_key: string) =>
            render(<AddonForm kind={kind} mode="manage" item={{ settings: { url: 'https://s.example.com', api_key } } as unknown as IntegrationItem} onSave={async () => {}} onRemove={() => {}} />)
        const locked = form('${secret:KEY}')
        expect(locked).toContain(LOCKED)
        expect(locked).toMatch(/<input[^>]*readOnly=""[^>]*value="https:\/\/s.example.com"/i)
        expect(locked).toContain('Remove SearXNG')
        expect(form('••••a91c')).not.toContain(LOCKED)
    })
})
