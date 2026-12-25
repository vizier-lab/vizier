import { globalSecrets } from '../api/endpoints/secrets'
import { SecretList } from '../screens/secrets/SecretList'

/** The secrets global MCP servers use, for people whose role manages them. */
export default function SettingsSecrets() {
    return (
        <SecretList
            store={globalSecrets}
            title="Global secrets"
            refused={{ title: 'You can’t open this page', message: 'Your role doesn’t include managing global secrets.' }}
            empty="Store a credential once and use it in the global MCP servers. Agents use the servers without ever seeing it."
            note="Only global MCP servers can use these. Agents never see them."
            replacing="Every agent connected to a server that uses it gets the new value from its next turn."
            unused="No global server uses it."
        />
    )
}
