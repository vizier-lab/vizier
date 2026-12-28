import { Banner, Button, ProgressBar } from '@vizier/design'
import { useLocation } from 'react-router'
import { installView } from '../../lib/updateInstall'
import { useDesktop } from '../../stores/desktop'

/** An update installing, shown on every screen but Settings › Desktop, which shows its own bar. */
export function UpdateBanner() {
    const install = useDesktop((s) => s.install)
    const installUpdate = useDesktop((s) => s.installUpdate)
    const { pathname } = useLocation()
    if (!install || pathname.startsWith('/settings/desktop')) return null
    const view = installView(install)
    if (view.state === 'failed') {
        return (
            <Banner
                tone="failed"
                title={view.label}
                message={view.detail}
                actions={
                    <Button variant="secondary" onClick={() => void installUpdate(install.version)}>
                        Try again
                    </Button>
                }
            />
        )
    }
    return (
        <Banner
            tone="working"
            title={install.version ? `Updating Vizier to ${install.version}` : 'Updating Vizier'}
            message={view.detail ?? view.label}
            meta={view.value === undefined ? undefined : `${Math.round(view.value)}%`}
        >
            <ProgressBar compact label={view.label} value={view.value} />
        </Banner>
    )
}
