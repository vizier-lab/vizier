import { renderToString } from 'react-dom/server'
import { MemoryRouter } from 'react-router'
import { expect, it, vi } from 'vitest'
import { useSession } from '../stores/session'
import SettingsLayout from './SettingsLayout'

const app = vi.hoisted(() => ({ authMode: 'http' }))
vi.mock('../api/transport', async (original) => ({ ...(await original<object>()), transport: app }))
vi.mock('../lib/useMobile', () => ({ useMobile: () => true }))

const render = (permissions: string[], page = 'secrets') => {
    useSession.setState({ user: { user_id: 'u1', username: 'alice', role_name: 'member', permissions } })
    return renderToString(
        <MemoryRouter initialEntries={[`/settings/${page}`]}>
            <SettingsLayout />
        </MemoryRouter>
    )
}

// The list above the page is the only way between Settings pages on a phone.
it('lists Global secrets on a phone only for someone who manages them', () => {
    expect(render(['settings:secrets'])).toContain('Global secrets')
    expect(render(['settings:integrations'])).not.toContain('Global secrets')
})

it('lists the app’s own pages in a narrow window of the app, and not in a browser', () => {
    expect(render([], 'agent-access')).not.toContain('Agent access')
    app.authMode = 'desktop'
    expect(render([], 'agent-access')).toContain('Agent access')
    app.authMode = 'http'
})
