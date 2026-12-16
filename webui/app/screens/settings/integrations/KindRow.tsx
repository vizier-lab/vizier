import { InstallSwitchRow } from '@vizier/design'
import type { InstallKind } from '../../../api/endpoints/installIntegrations'
import { Usage } from './InstallPage'

type Props = { kind: InstallKind; busy: boolean; onChange: (on: boolean) => void }

export function KindRow({ kind, busy, onChange }: Props) {
    return (
        <InstallSwitchRow
            kind={kind.id}
            name={kind.name}
            description={kind.description}
            usage={<Usage agents={kind.agents} on={kind.on} what={kind.name} page={kind.family === 'channel' ? 'channels' : 'addons'} />}
            checked={kind.on}
            busy={busy}
            onCheckedChange={onChange}
        />
    )
}
