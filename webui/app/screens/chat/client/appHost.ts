import { appFrameTicket, appQuery } from '../../../api/endpoints/apps'
import type { AppHost } from './SandboxedPage'

/** What the host does for an app's frame: its tickets and its database (spec 071). */
export const appHost = (appId: string): AppHost => ({
    appId,
    ticket: (version) => appFrameTicket(appId, version),
    query: (sql, params, mode) => appQuery(appId, sql, params, mode),
})
