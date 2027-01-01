import { PageBar, PageCrown } from '@vizier/design'
import { useMobile } from '../lib/useMobile'
import { FirstRun } from '../screens/home/FirstRun'
import { QuietHome } from '../screens/home/QuietHome'
import { ConnectionBanner } from '../screens/shared/ConnectionBanner'
import { NotificationsBell } from '../screens/shared/NotificationsBell'
import { PageBackdrop } from '../screens/shared/PageBackdrop'
import { ScrollUnder } from '../screens/shared/TopOverlay'
import { useAgents } from '../stores/agents'
import { useSession } from '../stores/session'

export default function Home() {
    const agents = useAgents((s) => s.agents)
    const loaded = useAgents((s) => s.loaded)
    const user = useSession((s) => s.user)
    const mobile = useMobile()
    const firstRun = loaded && agents.length === 0

    if (firstRun)
        return (
            <div className="relative isolate flex min-h-0 flex-1 flex-col">
                {!mobile && <PageCrown />}
                {!mobile && (
                    <div className="absolute top-16 right-20 z-10">
                        <NotificationsBell />
                    </div>
                )}
                {/* Below the bell, which is all the header a first run has. */}
                {!mobile && <ConnectionBanner className="mt-48 pt-12" />}
                <div className="flex min-h-0 flex-1 flex-col overflow-y-auto">
                    <div className="mx-auto w-full max-w-760 px-32 pt-48 pb-32 max-sm:px-20 max-sm:pt-24">
                        <FirstRun hello={user ? `Welcome, ${user.username}.` : 'Welcome.'} />
                    </div>
                </div>
            </div>
        )
    if (!loaded) return null

    // The phone's header is the shell's, with the bell already in it.
    if (mobile)
        return (
            <PageBackdrop page="home" narrow>
                <QuietHome phone />
            </PageBackdrop>
        )

    return (
        <PageBackdrop page="home">
            <ScrollUnder bar={<PageBar actions={<NotificationsBell />}>{null}</PageBar>}>
                <QuietHome phone={false} />
            </ScrollUnder>
        </PageBackdrop>
    )
}
