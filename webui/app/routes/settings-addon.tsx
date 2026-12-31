import { useState } from 'react'
import { useParams } from 'react-router'
import { PERMISSIONS, useCan } from '../lib/access'
import { AddonPolicy } from '../screens/settings/integrations/AddonPolicy'
import { NoAccess } from '../screens/settings/integrations/InstallPage'
import { PageFrame } from '../screens/shared/PageFrame'

/** One addon for the whole install: which agents have it, and which settings are decided for them. */
export default function SettingsAddon() {
    const { kind: id = '' } = useParams()
    const allowed = useCan(PERMISSIONS.integrations)
    const [name, setName] = useState<string>()

    if (!allowed) return <NoAccess title="Addons" />
    return (
        <PageFrame title={name ?? 'Addon'} width="column" back={{ href: '/settings/addons', label: 'Addons' }}>
            <AddonPolicy key={id} id={id} onName={setName} />
        </PageFrame>
    )
}
