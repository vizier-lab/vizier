import { Skeleton } from '@vizier/design'
import { useCallback, useEffect, useState } from 'react'
import { useParams } from 'react-router'
import { getPolicy, listInstallKinds, type ConnectionPolicy, type InstallKind } from '../api/endpoints/installIntegrations'
import { integrationKinds, type Kind } from '../api/endpoints/integrations'
import { PERMISSIONS, useCan } from '../lib/access'
import { GlobalSecretsProvider } from '../screens/secrets/SecretsProvider'
import { LoadFailed, NoAccess, Usage } from '../screens/settings/integrations/InstallPage'
import { PolicyForm } from '../screens/settings/integrations/PolicyForm'
import { Section } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { toast } from '../stores/toasts'

/** One addon for the whole install: which agents have it, and which settings are decided for them. */
export default function SettingsAddon() {
    const { kind: id = '' } = useParams()
    const allowed = useCan(PERMISSIONS.integrations)
    const [data, setData] = useState<{ kind: Kind; use: InstallKind; policy: ConnectionPolicy }>()
    const [failed, setFailed] = useState(false)
    // A saved form starts again from what the server kept.
    const [saves, setSaves] = useState(0)

    const load = useCallback(async () => {
        setFailed(false)
        try {
            const [kinds, installed, policy] = await Promise.all([integrationKinds('addon'), listInstallKinds(), getPolicy({ kind: 'addon', id })])
            const kind = kinds.find((k) => k.id === id)
            const use = installed.find((k) => k.id === id)
            if (!kind || !use) return setFailed(true)
            setData({ kind, use, policy })
            setSaves((n) => n + 1)
        } catch {
            setFailed(true)
        }
    }, [id])
    useEffect(() => {
        if (allowed) void load()
    }, [allowed, load])

    if (!allowed) return <NoAccess title="Addons" />
    const name = data?.kind.name ?? 'Addon'
    return (
        <PageFrame title={name} width="column" back={{ href: '/settings/addons', label: 'Addons' }}>
            {failed ? (
                <LoadFailed what="this addon" onRetry={() => void load()} />
            ) : !data ? (
                <Skeleton lines={8} />
            ) : (
                <GlobalSecretsProvider>
                    <PolicyForm
                        key={`${id}-${saves}`}
                        subject={{ kind: 'addon', id }}
                        name={name}
                        on={data.use.on}
                        policy={data.policy}
                        fields={data.kind.fields}
                        onSaved={async () => {
                            await load()
                            toast.success(`${name} saved`)
                        }}
                    >
                        <Section title="In use">
                            <span className="type-ui">
                                <Usage agents={data.use.agents} on={data.use.on} what={name} page="addons" />
                            </span>
                        </Section>
                    </PolicyForm>
                </GlobalSecretsProvider>
            )}
        </PageFrame>
    )
}
