import { EmptyState, Skeleton } from '@vizier/design'
import { PERMISSIONS, useCan } from '../lib/access'
import { LoadFailed, NoAccess, useQuestion } from '../screens/settings/integrations/InstallPage'
import { KindRow } from '../screens/settings/integrations/KindRow'
import { questionFor, useInstallKinds } from '../screens/settings/integrations/useInstallKinds'
import { SettingsFrame } from '../screens/shared/SettingsFrame'

/** The chat apps this install lets agents connect to. */
export default function SettingsChannels() {
    const allowed = useCan(PERMISSIONS.integrations)
    const { kinds, failed, reload, save, isSaving } = useInstallKinds(allowed)
    const { ask, dialog } = useQuestion()
    if (!allowed) return <NoAccess title="Channels" />
    const channels = kinds?.filter((k) => k.family === 'channel')

    return (
        <SettingsFrame
            title="Channels"
            description="Chat apps where people can reach agents. Turning one off disconnects every agent’s bot there and keeps its setup."
        >
            {failed ? (
                <LoadFailed what="channels" onRetry={reload} />
            ) : !channels ? (
                <Skeleton lines={6} />
            ) : channels.length === 0 ? (
                <EmptyState icon="channels" title="No chat apps in this build" message="This server was built without any. Agents still talk in the WebUI." />
            ) : (
                <div className="-mx-16 flex flex-col">
                    {channels.map((kind) => (
                        <KindRow key={kind.id} kind={kind} busy={isSaving(kind.id)} onChange={(on) => ask(questionFor(kind, on), () => void save(kind, on))} />
                    ))}
                </div>
            )}
            {dialog}
        </SettingsFrame>
    )
}
