import { renderToString } from 'react-dom/server'
import { MemoryRouter } from 'react-router'
import { describe, expect, it } from 'vitest'
import { useSession } from '../../stores/session'
import { SettingsSidebar } from './SettingsSidebar'

const render = (permissions: string[]) => {
    useSession.setState({ user: { user_id: 'u1', username: 'alice', role_name: 'member', permissions } })
    return renderToString(
        <MemoryRouter>
            <SettingsSidebar active="profile" admin={false} />
        </MemoryRouter>
    )
}

describe('the Settings rail', () => {
    it('links to Shared conversations for someone who may share conversations', () => {
        expect(render(['agents:share_conversations'])).toContain('/settings/shares')
    })

    it('leaves it out for anyone else', () => {
        expect(render([])).not.toContain('/settings/shares')
    })

    it('shows Connections only to someone who decides what agents can use', () => {
        const pages = ['/settings/channels', '/settings/addons', '/settings/mcp']
        const shown = render(['settings:integrations'])
        for (const page of pages) expect(shown).toContain(page)
        // Managing the connections of one's own agents is another matter.
        const hidden = render(['agents:integrations', 'agents:manage_all'])
        for (const page of pages) expect(hidden).not.toContain(page)
    })

    it('shows Global secrets only to someone who manages them, and only that with nothing else', () => {
        expect(render(['settings:integrations'])).not.toContain('/settings/secrets')
        const shown = render(['settings:secrets'])
        expect(shown).toContain('/settings/secrets')
        expect(shown).not.toContain('/settings/mcp')
    })

    it('shows Cleanup only to someone whose role has it, even with no other admin page', () => {
        const shown = render(['settings:cleanup'])
        expect(shown).toContain('/settings/cleanup')
        expect(shown).not.toContain('/settings/users')
        expect(render(['users:manage'])).not.toContain('/settings/cleanup')
    })
})
