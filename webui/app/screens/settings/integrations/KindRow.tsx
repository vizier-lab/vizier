import { EntryRow, IntegrationLogo, integrationBrands } from '@vizier/design'
import type { InstallKind } from '../../../api/endpoints/installIntegrations'
import { UsageSwitch } from './InstallPage'

type Props = { kind: InstallKind; busy: boolean; onChange: (on: boolean) => void }

/** A chat app or an addon: how many agents use it, and whether they may. */
export function KindRow({ kind, busy, onChange }: Props) {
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
            action={
                <UsageSwitch
                    agents={kind.agents}
                    on={kind.on}
                    what={kind.name}
                    page={kind.family === 'channel' ? 'channels' : 'addons'}
                    label={`${kind.name} allowed`}
                    busy={busy}
                    onChange={onChange}
                />
            }
        />
    )
}
