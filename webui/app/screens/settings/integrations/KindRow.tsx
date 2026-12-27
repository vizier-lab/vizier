import { EntryRow, IntegrationLogo, integrationBrands } from '@vizier/design'
import type { InstallKind } from '../../../api/endpoints/installIntegrations'
import type { Availability } from '../../../lib/policy'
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
            lead={
                integrationBrands[kind.id] ? (
                    <IntegrationLogo kind={kind.id} size={24} aria-hidden />
                ) : (
                    <span aria-hidden className="grid size-24 place-items-center rounded-sm bg-raised type-small-medium text-soft">
                        {kind.name.slice(0, 1).toUpperCase()}
                    </span>
                )
            }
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
