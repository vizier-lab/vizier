import { Skeleton } from '@vizier/design'
import { useCallback, useEffect, useState } from 'react'
import { getPolicy, listInstallKinds, type ConnectionPolicy, type InstallKind } from '../../../api/endpoints/installIntegrations'
import { integrationKinds, type Kind } from '../../../api/endpoints/integrations'
import { toast } from '../../../stores/toasts'
import { GlobalSecretsProvider } from '../../secrets/SecretsProvider'
import { Section } from '../../shared/Entries'
import { LoadFailed, Usage } from './InstallPage'
import { PolicyForm } from './PolicyForm'

type Props = { id: string; onName?: (name: string) => void; /** Something new has no agents to tell about. */ fresh?: boolean }

/** Which agents have an addon, and which of its settings are decided for them. */
export function AddonPolicy({ id, onName, fresh }: Props) {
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
            onName?.(kind.name)
        } catch {
            setFailed(true)
        }
    }, [id]) // eslint-disable-line react-hooks/exhaustive-deps
    useEffect(() => {
        void load()
    }, [load])

    if (failed) return <LoadFailed what="this addon" onRetry={() => void load()} />
    if (!data) return <Skeleton lines={8} />
    const { kind, use, policy } = data
    return (
        <GlobalSecretsProvider>
            <PolicyForm
                key={`${id}-${saves}`}
                subject={{ kind: 'addon', id }}
                name={kind.name}
                on={use.on}
                policy={policy}
                fields={kind.fields}
                onSaved={async () => {
                    await load()
                    toast.success(`${kind.name} saved`)
                }}
            >
                {!fresh && (
                    <Section title="In use">
                        <span className="type-ui">
                            <Usage agents={use.agents} on={use.on} what={kind.name} page="addons" />
                        </span>
                    </Section>
                )}
            </PolicyForm>
        </GlobalSecretsProvider>
    )
}
