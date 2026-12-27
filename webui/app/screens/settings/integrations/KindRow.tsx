import { EntryRow } from '@vizier/design'
import type { InstallKind } from '../../../api/endpoints/installIntegrations'
import type { Availability } from '../../../lib/policy'
import { KindLogo } from '../../integrations/KindLogo'
import { useGo } from '../../shared/Entries'
import { UsagePick, UsageSwitch } from './InstallPage'

type Props = {
    kind: InstallKind
    busy: boolean
    onChange: (on: boolean) => void
    /** An addon can be given to agents too, and has a page for how. */
    onAvailability?: (value: Availability) => void
}

export const availabilityOf = (kind: InstallKind): Availability => (kind.on ? kind.availability : 'off')

/** A chat app or an addon: how many agents use it, and whether they may, or have to. */
export function KindRow({ kind, busy, onChange, onAvailability }: Props) {
    const go = useGo()
    return (
        <EntryRow
            lead={<KindLogo kind={kind.id} />}
            name={kind.name}
            detail={kind.description}
            off={!kind.on}
            {...(onAvailability && go(`/settings/addons/${encodeURIComponent(kind.id)}`))}
            action={
                onAvailability ? (
                    <UsagePick agents={kind.agents} value={availabilityOf(kind)} what={kind.name} page="addons" busy={busy} onChange={onAvailability} />
                ) : (
                    <UsageSwitch
                        agents={kind.agents}
                        on={kind.on}
                        what={kind.name}
                        page={kind.family === 'channel' ? 'channels' : 'addons'}
                        label={`${kind.name} allowed`}
                        busy={busy}
                        onChange={onChange}
                    />
                )
            }
        />
    )
}
