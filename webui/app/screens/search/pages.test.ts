import { describe, expect, it, vi } from 'vitest'
import routes from '../../routes'
import { AGENT_PAGES, SETTINGS_PAGES } from './pages'
import { PAGE_PATH } from '../shell/pages'

vi.mock('../../api/transport', () => ({ transport: { authMode: 'http' } }))

type Route = { path?: string; children?: Route[] }
const paths = (list: Route[]): string[] => list.flatMap((r) => [...(r.path ? [`/${r.path}`] : []), ...paths(r.children ?? [])])

/** Routes that are not a place to jump to by name: a form, one item of a list, a redirect, a
 * signed-out page. A new route goes here or into the registry. */
const NOT_PAGES = [
    '/login',
    '/onboarding',
    '/settings/plugins/install/:install?',
    '/settings/plugins/:plugin',
    '/share/:shareId',
    '/companion',
    '/connect',
    '/agents/new',
    '/agents/import',
    '/apps/:appId',
    '/apps/:appId/:topicId',
    '/settings/collections/:collectionId',
    '/:agentId/chat',
    '/:agentId/chat/read',
    '/:agentId/chat/:topicId',
    '/:agentId/tasks/:slug',
    '/:agentId/tasks/:slug/edit',
    '/:agentId/triggers/:slug',
    '/:agentId/triggers/:slug/edit',
    '/:agentId/skills/:slug',
    '/:agentId/skills/:slug/edit',
    '/:agentId/functions/:name',
    '/:agentId/functions/:name/edit',
    '/:agentId/connections/channels/:kind',
    '/:agentId/dream',
    '/:agentId/integrations/*',
    '/:agentId/settings',
    '/:agentId/details',
    '/settings',
    '/settings/appearance/:schemeId',
    '/settings/addons/:kind',
    '/settings/mcp/:server',
    '/settings/password',
    '/settings/providers/add',
    '/settings/roles/:roleId',
    '/*',
]

describe('the page registry', () => {
    it('lists every route, or leaves it out on purpose', () => {
        const listed = [...SETTINGS_PAGES.map((p) => p.path), ...AGENT_PAGES.map((p) => `/:agentId${PAGE_PATH[p.page]}`)]
        const known = new Set([...listed, ...NOT_PAGES, '/:agentId/memory/*'])
        expect(paths(routes as Route[]).filter((p) => !known.has(p))).toEqual([])
    })
})
