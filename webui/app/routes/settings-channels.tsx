import { EmptyState, EntryList, Skeleton } from '@vizier/design'
import { PERMISSIONS, useCan } from '../lib/access'
import { LoadFailed, NoAccess, useQuestion } from '../screens/settings/integrations/InstallPage'
import { KindRow } from '../screens/settings/integrations/KindRow'
import { questionFor, useInstallKinds } from '../screens/settings/integrations/useInstallKinds'
import { Section, Sections } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'

/** The chat apps this install lets agents connect to. */
export default function SettingsChannels() {
    const allowed = useCan(PERMISSIONS.integrations)
    const { kinds, failed, reload, save, isSaving } = useInstallKinds(allowed)
    const { ask, dialog } = useQuestion()
    if (!allowed) return <NoAccess title="Channels" />
    const channels = kinds?.filter((k) => k.family === 'channel')

    return (
        <PageFrame title="Channels" width="column">
            {failed ? (
                <LoadFailed what="channels" onRetry={reload} />
            ) : !channels ? (
                <Skeleton variant="sections" />
            ) : channels.length === 0 ? (
                <EmptyState icon="channels" title="No chat apps in this build" message="This server was built without any. Agents still talk in the WebUI." />
            ) : (
                <Sections>
                    <Section title="Chat apps" description="Where people can reach agents. Turning one off disconnects every agent’s bot there and keeps its setup.">
                        <EntryList aria-label="Chat apps">
                            {channels.map((kind) => (
                                <KindRow key={kind.id} kind={kind} busy={isSaving(kind.id)} onChange={(on) => ask(questionFor(kind, on), () => void save(kind, on))} />
                            ))}
                        </EntryList>
                    </Section>
                </Sections>
            )}
            {dialog}
        </PageFrame>
    )
}
