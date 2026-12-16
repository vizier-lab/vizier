/** A document's own page: `/agent/memory/bundle/dir/doc`, with no `.md`. */
export const docHref = (agentId: string, bundle: string, path: string) =>
    `/${agentId}/memory/${encodeURIComponent(bundle)}/${path.replace(/\.md$/, '').split('/').map(encodeURIComponent).join('/')}`

/** A document opened from a conversation, or from its bundle's map, carries it as `?from=`, so going back returns there. */
export const docFrom = (agentId: string, bundle: string, path: string, from: string) =>
    `${docHref(agentId, bundle, path)}?from=${encodeURIComponent(from)}`

/** The conversation a document was opened from, if `from` names one of this agent's. */
export const chatFrom = (agentId: string, from: string | null) => (from?.startsWith(`/${agentId}/chat/`) ? from : null)

export const bundleHref = (agentId: string, bundle: string) => `/${agentId}/memory/${encodeURIComponent(bundle)}`

/** The bundle as a map of its documents. */
export const bundleMapHref = (agentId: string, bundle: string) => `${bundleHref(agentId, bundle)}?view=map`

/** The bundle's map, if `from` names it. */
export const mapFrom = (agentId: string, bundle: string, from: string | null) => (from === bundleMapHref(agentId, bundle) ? from : null)
