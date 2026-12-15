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
    it('links to My shares for someone who may share conversations', () => {
        expect(render(['agents:share_conversations'])).toContain('/settings/shares')
    })

    it('leaves it out for anyone else', () => {
        expect(render([])).not.toContain('/settings/shares')
    })
})
