import { renderToString } from 'react-dom/server'
import { MemoryRouter } from 'react-router'
import { describe, expect, it, vi } from 'vitest'
import { HIDDEN_TITLE, MySharesPage, ShareRow, shareActions } from './MySharesPage'
import { useSession } from '../../stores/session'

vi.mock('../../api/shares', () => ({
    listShares: vi.fn(async () => [
        {
            share_id: 's1',
            title: 'Trip planning',
            agent_id: 'a1',
            agent_name: 'Atlas',
            topic_id: 't1',
            audience: 'public',
            people_count: 0,
            include_trail: false,
            size_bytes: 1024,
            created_at: 1790000000000,
            revoked_at: null,
            removals: {},
        },
        {
            share_id: 's2',
            title: 'Revoked share',
            agent_id: 'a1',
            agent_name: 'Atlas',
            topic_id: 't1',
            audience: 'specific',
            people_count: 2,
            include_trail: true,
            size_bytes: 2048,
            created_at: 1780000000000,
            revoked_at: 1780000100000,
            removals: {},
        },
    ]),
    revokeShare: vi.fn(async () => {}),
    getShare: vi.fn(),
    sharePath: (id: string) => `/share/${encodeURIComponent(id)}`,
}))

const page = () =>
    renderToString(
        <MemoryRouter>
            <MySharesPage />
        </MemoryRouter>
    )

describe('MySharesPage', () => {
    it('renders the page header', () => {
        useSession.setState({
            user: {
                user_id: 'u1',
                username: 'alice',
                role_name: 'member',
                permissions: ['agents:share_conversations'],
            },
        })
        const html = page()
        expect(html).toContain('Shared conversations')
    })

    it('shows the Mine and All switch only for users who manage every agent', () => {
        // Non-admin
        useSession.setState({
            user: {
                user_id: 'u1',
                username: 'alice',
                role_name: 'member',
                permissions: ['agents:share_conversations'],
            },
        })
        let html = page()
        expect(html).not.toContain('Whose conversations')

        // Admin
        useSession.setState({
            user: {
                user_id: 'root',
                username: 'root',
                role_name: 'system',
                permissions: ['agents:manage_all', 'agents:share_conversations'],
            },
        })
        html = page()
        expect(html).toContain('Whose conversations')
    })
})

describe('ShareRow', () => {
    const base = {
        share_id: 's1',
        title: 'Trip planning',
        agent_id: 'a1',
        agent_name: 'Atlas',
        topic_id: 't1',
        audience: 'public' as const,
        people_count: 0,
        include_trail: false,
        size_bytes: 1,
        created_at: 1790000000000,
        revoked_at: null,
        removals: { credentials: 0, paths: 0, recall: 0, reasoning: 0, media: 0 },
    }
    const noop = () => undefined
    const row = (item: Parameters<typeof ShareRow>[0]['item'], all = false) =>
        renderToString(<ShareRow item={item} all={all} onCopy={noop} onDownload={noop} onRevoke={noop} />)

    it('an own share opens at /share/<id> and can be copied, downloaded and revoked', () => {
        expect(row(base)).toContain('href="/share/s1"')
        expect(row(base)).toContain('anyone with the link')
        expect(shareActions(base, false)).toEqual({ open: true, copy: true, download: true, revoke: true })
    })

    it('an admin-list item without a title shows no title and can only be revoked', () => {
        const { title: _omit, ...hidden } = base
        const item = { ...hidden, creator_name: 'bob', audience: 'specific' as const, people_count: 3 }
        const html = row(item, true)
        expect(html).toContain(HIDDEN_TITLE)
        expect(html).not.toContain('undefined')
        expect(html).not.toContain('href=')
        expect(html).toContain('3 people')
        expect(html).toContain('by bob')
        expect(shareActions(item, true)).toEqual({ open: false, copy: false, download: false, revoke: true })
    })

    it('an admin can open a share they are in the audience of, but not download it (author only)', () => {
        expect(row({ ...base, creator_name: 'bob' }, true)).toContain('href="/share/s1"')
        expect(shareActions(base, true)).toMatchObject({ open: true, download: false })
    })

    it('a revoked share offers no actions', () => {
        const revoked = { ...base, revoked_at: 1790000100000 }
        expect(row(revoked)).not.toContain('<button')
        expect(row(revoked)).not.toContain('href=')
        expect(shareActions(revoked, false)).toEqual({ open: false, copy: false, download: false, revoke: false })
    })
})
