/** A document's own page: `/agent/memory/bundle/dir/doc`, with no `.md`. */
export const docHref = (agentId: string, bundle: string, path: string) =>
    `/${agentId}/memory/${encodeURIComponent(bundle)}/${path.replace(/\.md$/, '').split('/').map(encodeURIComponent).join('/')}`

/** A document opened from a conversation carries it as `?from=`, so going back returns there. */
export const docFromChat = (agentId: string, bundle: string, path: string, chat: string) =>
    `${docHref(agentId, bundle, path)}?from=${encodeURIComponent(chat)}`

/** The conversation a document was opened from, if `from` names one of this agent's. */
export const chatFrom = (agentId: string, from: string | null) => (from?.startsWith(`/${agentId}/chat/`) ? from : null)

export const bundleHref = (agentId: string, bundle: string) => `/${agentId}/memory/${encodeURIComponent(bundle)}`
