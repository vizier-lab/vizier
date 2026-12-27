import { useEffect } from 'react'
import { Links, Meta, Outlet, Scripts, ScrollRestoration, useNavigate } from 'react-router'
import { MotionProvider } from '@vizier/design'
// Before the app's own stylesheet, so `.katex-display`'s overflow rule can follow it.
import 'katex/dist/katex.min.css'
import './app.css'
import './lib/clientTools/builtin'
import { transport } from './api/transport'
import { bootstrapView } from './lib/desktop'
import { registerServiceWorker } from './lib/pwa/register'
import { watchForUpdate } from './lib/pwa/update'
import { PRE_PAINT_SCRIPT, THEME_COLORS } from './lib/themes/apply'
import { Bootstrap } from './screens/desktop/Bootstrap'
import { FirstRun } from './screens/desktop/FirstRun'
import { AccountDialogs } from './screens/accounts/AccountDialogs'
import { RuntimeBanner } from './screens/desktop/RuntimeBanner'
import { UpdateBanner } from './screens/desktop/UpdateBanner'
import { activeAccount, useAccounts } from './stores/accounts'
import { useAgentAccess } from './stores/agentAccess'
import { useAppearance } from './stores/appearance'
import { useBackground } from './stores/background'
import { isIsland, useCompanion } from './stores/companion'
import { useDesktop } from './stores/desktop'
import { endRemote } from './stores/ending'
import { useNotifications } from './stores/notifications'
import { toast, useToasts } from './stores/toasts'
import { openImport } from './screens/agents/openImport'


export function Layout({ children }: { children: React.ReactNode }) {
    return (
        <html lang="en">
            <head>
                <meta charSet="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover" />
                <title>Vizier</title>
                <link rel="icon" type="image/svg+xml" href="/favicon.svg" />
                <link rel="apple-touch-icon" href="/icons/icon-192.png" />
                <link rel="manifest" href="/manifest.webmanifest" />
                <meta name="theme-color" content={THEME_COLORS.dark} />
                <meta name="color-scheme" content="light dark" />
                {/* iOS ignores parts of the manifest. */}
                <meta name="mobile-web-app-capable" content="yes" />
                <meta name="apple-mobile-web-app-capable" content="yes" />
                <meta name="apple-mobile-web-app-status-bar-style" content="black-translucent" />
                <meta name="apple-mobile-web-app-title" content="Vizier" />
                {/* The stored scheme before first paint; nothing stored follows the OS. */}
                <script dangerouslySetInnerHTML={{ __html: PRE_PAINT_SCRIPT }} />
                <Meta />
                <Links />
            </head>
            <body className="bg-ground text-fg">
                <MotionProvider>{children}</MotionProvider>
                <ScrollRestoration />
                <Scripts />
            </body>
        </html>
    )
}

export default function App() {
    return isIsland ? <IslandApp /> : <MainApp />
}

/** The companion island's window: the same stores, but none of what belongs to the main window. */
function IslandApp() {
    const { ready, init } = useDesktop()
    const loaded = useAccounts((s) => s.loaded)
    useEffect(() => {
        init()
        useAccounts.getState().init()
        useCompanion.getState().init()
        useAgentAccess.getState().init()
        const stop = [useAppearance.getState().init(), useBackground.getState().init()]
        return () => stop.forEach((off) => off())
    }, [init])
    return ready && loaded ? <Outlet /> : null
}

function MainApp() {
    const navigate = useNavigate()
    const { desktop, ready, state, update, init } = useDesktop()

    const accounts = useAccounts()
    useEffect(() => init(), [init])
    useEffect(() => useCompanion.getState().init(), [])
    useEffect(() => useAgentAccess.getState().init(), [])
    useEffect(() => accounts.init(), []) // eslint-disable-line react-hooks/exhaustive-deps
    useEffect(() => useAppearance.getState().init(), [])
    useEffect(() => useBackground.getState().init(), [])

    // The web app's own updater: the worker waits for the person, so nothing reloads on its own.
    useEffect(() => registerServiceWorker(), [])
    useEffect(
        () =>
            watchForUpdate((apply) =>
                useToasts.getState().push(
                    { tone: 'info', title: 'A new version of Vizier is available', message: 'Select to load it.', onSelect: apply },
                    12000
                )
            ),
        []
    )

    // Notifications, `vizier://` links and the tray ask the window to go somewhere.
    useEffect(() => {
        if (!desktop) return
        let off: (() => void) | undefined
        let gone = false
        // A file opened with the app arrives as a link to this path, then is asked for.
        const go = (href: string) => {
            if (href === '/notifications') useNotifications.getState().openPanel()
            else if (href === '/import-file')
                void transport.desktop!.takeImport().then(
                    (file) => file && openImport(file, navigate),
                    (e: unknown) => toast.error('That file can’t be imported', e instanceof Error ? e.message : String(e))
                )
            else navigate(href)
        }
        void transport.desktop!.onNavigate(go).then((fn) => {
            if (gone) fn()
            else {
                off = fn
                void transport.desktop!.ready()
            }
        })
        return () => {
            gone = true
            off?.()
        }
    }, [desktop, navigate])

    // Quitting takes this computer from the person's other devices, so the shell asks here first.
    useEffect(() => {
        if (!desktop) return
        const shell = transport.desktop!
        const off = shell.onQuitAsked(() => void endRemote({ kind: 'quit' }).then((yes) => shell.quit(yes)))
        return () => void off.then((fn) => fn())
    }, [desktop])

    // A new version is offered once, as a toast whose action installs it.
    useEffect(() => {
        if (!update?.available) return
        useToasts.getState().push(
            {
                tone: 'info',
                title: `Vizier ${update.version ?? ''} is available`.replace('  ', ' '),
                message: 'Select to install and restart.',
                onSelect: () => void useDesktop.getState().installUpdate(update.version),
            },
            12000
        )
    }, [update?.version, update?.available]) // eslint-disable-line react-hooks/exhaustive-deps

    if (!ready || (desktop && !accounts.loaded)) return null
    if (desktop && (accounts.active === null || accounts.firstRun)) return <FirstRun />
    // The engine's states belong to This computer; a server account's are the session's to show.
    const onServer = activeAccount(accounts)?.kind === 'server'
    if (desktop && !onServer && bootstrapView(state) !== 'app') return <Bootstrap state={state} />
    return (
        <>
            {desktop && <AccountDialogs />}
            {desktop && !onServer && <RuntimeBanner />}
            {desktop && <UpdateBanner />}
            <Outlet />
        </>
    )
}
