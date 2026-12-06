import type { AgentDetailsPage } from '@vizier/design'
import { PAGE_PATH } from '../screens/shell/pages'

/** Where a row of an agent's details leads. */
export function detailsHref(agentId: string, page: AgentDetailsPage): string {
    return `/${agentId}${PAGE_PATH[page]}`
}

/** An agent's details page. */
export const detailsPath = (agentId: string) => `/${agentId}/details`
