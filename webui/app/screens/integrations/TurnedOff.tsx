import { TextLink } from '@vizier/design'
import { PERMISSIONS, useCan } from '../../lib/access'

/**
 * Where to turn it on again, for someone who may. Everyone else gets nothing here, and the
 * state's own words: "Turned off by an admin".
 */
export function useTurnedOffLabel(page: 'channels' | 'addons' | 'mcp') {
    const may = useCan(PERMISSIONS.integrations)
    return may ? <TextLink href={`/settings/${page}`}>Turned off in Settings</TextLink> : undefined
}

/** Under the row of something that is off for the whole install. */
export function TurnedOffNote({ page }: { page: 'channels' | 'addons' | 'mcp' }) {
    return <p className="type-ui text-muted">{useTurnedOffLabel(page) ?? 'An admin turned this off for every agent.'}</p>
}
