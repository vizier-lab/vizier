import { Button, EntryList, EntryRow, FilterTabs, Notice, Sigil, Skeleton, Switch } from '@vizier/design'
import { useCallback, useEffect, useState } from 'react'
import { transport, type CompanionLevel, type SavedBrowser } from '../api/transport'
import { errorText } from '../lib/desktop'
import { assetSrc } from '../lib/fileUrls'
import { longDate } from '../lib/format'
import { showKeys } from '../lib/shortcuts/keys'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { Section, Sections, useGo } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { activeAccount, useAccounts } from '../stores/accounts'
import { useAgentAccess } from '../stores/agentAccess'
import { useAgents } from '../stores/agents'
import { GLOBAL, keysOf, useShortcuts } from '../stores/shortcuts'
import { toast } from '../stores/toasts'

const LEVELS: { value: CompanionLevel; label: string; means: string }[] = [
    { value: 'point', label: 'Look and point', means: 'They read what you share and mark where to click. You do the clicking.' },
    {
        value: 'click',
        label: 'Click and type',
        means: 'They also work in the windows you share, in the background. Your pointer stays where it is. They ask once per session, and again before anything that may send, buy or delete.',
    },
    {
        value: 'borrow',
        label: 'Borrow the mouse',
        means: 'They also take your mouse and keyboard, one step at a time, in programs that ignore background clicks. They ask once per session, and again before anything that may send, buy or delete.',
    },
]

/** "Used today", "Used 3 days ago", then a date. */
export function usedWhen(at: number, now: Date = new Date()): string {
    const day = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime()
    const days = Math.round((day(now) - day(new Date(at))) / 86_400_000)
    if (days <= 0) return 'Used today'
    if (days === 1) return 'Used yesterday'
    return days < 7 ? `Used ${days} days ago` : `Used ${longDate(at, now)}`
}

/** What agents may do on this computer: one choice for all of them, which the app enforces. */
export default function SettingsAgentAccess() {
    const access = useAgentAccess()
    const [problem, setProblem] = useState<string>()
    const server = useAccounts((s) => {
        const account = activeAccount(s)
        return account?.kind === 'server' ? account.label : undefined
    })
    const changedKeys = useShortcuts((s) => s.changed)
    const go = useGo()

    // The level is asked of the account, which may not have answered when the app started.
    useEffect(() => void useAgentAccess.getState().refresh().catch(() => {}), [])

    if (!transport.desktop) return null

    // A switch moves once the app has answered, so where it stands is what holds. It is not disabled
    // meanwhile, which would take the focus from someone using the keyboard.
    const change = async (what: Parameters<typeof access.change>[0]) => {
        setProblem(undefined)
        try {
            await access.change(what)
        } catch (e) {
            setProblem(errorText(e, 'The settings could not be saved.'))
        }
    }

    const level = LEVELS.find((l) => l.value === access.level)
    const keys = keysOf(GLOBAL, changedKeys)

    return (
        <PageFrame title="Agent access" width="column">
            {problem && (
                <Notice className="mb-24" tone="failed" title="Nothing was changed">
                    {problem}
                </Notice>
            )}
            {!access.ready ? (
                <Skeleton variant="sections" />
            ) : (
                <>
                    <Sections>
                        <Section title="Web browser" description="Their own window, apart from your browser.">
                            <EntryList aria-label="Web browser">
                                <EntryRow
                                    name="Let agents browse"
                                    detail="While you chat with them in this app"
                                    action={<Switch aria-label="Let agents browse" checked={access.browser} onCheckedChange={(browser) => void change({ browser })} />}
                                />
                            </EntryList>
                            <SavedBrowsers />
                        </Section>

                        <Section title="Companion" description="An agent beside you, in any program.">
                            <EntryList aria-label="Companion">
                                <EntryRow
                                    name="Let agents join you"
                                    detail="They see only what you share"
                                    action={<Switch aria-label="Let agents join you" checked={access.companion} onCheckedChange={(companion) => void change({ companion })} />}
                                />
                            </EntryList>
                            {access.companion && (
                                <>
                                    <div className="flex flex-col gap-8 pt-12">
                                        <span className="type-ui-medium text-soft">How far they may go</span>
                                        <FilterTabs<CompanionLevel | ''>
                                            fill
                                            aria-label="How far they may go"
                                            value={access.level ?? ''}
                                            options={LEVELS}
                                            onChange={(next) => next && void change({ level: next })}
                                        />
                                        {/* As tall as the longest of the three, so that choosing one moves nothing. */}
                                        <p className="min-h-80 lg:min-h-60 max-w-[62ch] type-ui-para text-muted">
                                            {level?.means ?? `Not known yet: ${server ?? 'Vizier'} hasn’t said what your agents were allowed before. Choose one, or come back in a moment.`}
                                        </p>
                                    </div>
                                    <EntryList aria-label="Companion’s keys">
                                        <EntryRow name="Keys" detail="Open it from any program" fact={keys ? showKeys(keys) : 'Not set'} {...go('/settings/shortcuts')} />
                                    </EntryList>
                                    <p className="pt-12 type-small-para text-faint">What they read, and the pictures they take, are saved with the conversation{server ? ` on ${server}` : ''}.</p>
                                </>
                            )}
                        </Section>
                    </Sections>
                    <p className="mt-24 border-t border-border pt-24 type-small-para text-faint">
                        Applies to every agent you chat with in this app, whichever account you use. Your other computers have their own settings.
                    </p>
                </>
            )}
        </PageFrame>
    )
}

/** The agents that have browsed here. Whether they are signed in anywhere is not known. */
function SavedBrowsers() {
    const agents = useAgents((s) => s.agents)
    const account = useAccounts((s) => s.active)
    const [saved, setSaved] = useState<SavedBrowser[]>([])
    const [forgetting, setForgetting] = useState<{ id: string; name: string } | null>(null)
    const [busy, setBusy] = useState(false)
    const [error, setError] = useState<string>()

    const load = useCallback(async () => {
        try {
            setSaved((await transport.desktop?.browser.saved()) ?? [])
        } catch (e) {
            console.error('the saved browsers could not be read', e)
        }
    }, [])
    useEffect(() => void load(), [load, account, agents])

    if (!saved.length) return null

    const forget = async () => {
        if (!forgetting) return
        setBusy(true)
        setError(undefined)
        try {
            await transport.desktop?.browser.forgetSignins(forgetting.id)
            setForgetting(null)
            toast.success(`${forgetting.name} is signed out everywhere`)
            await load()
        } catch (e) {
            setError(errorText(e, 'The sign-ins were not forgotten.'))
        } finally {
            setBusy(false)
        }
    }

    return (
        <div role="group" aria-label="Saved browsers" className="flex flex-col pt-12">
            <span className="type-ui-medium text-soft">Saved browsers</span>
            <p className="pt-2 pb-16 type-ui-para text-muted">An agent stays signed in to the sites you signed it in to, even while this is off.</p>
            <EntryList aria-label="Saved browsers">
                {saved.map(({ agent_id: id, last_used }) => {
                    const agent = agents.find((a) => a.agent_id === id)
                    const name = agent?.name ?? id
                    return (
                        <EntryRow
                            key={id}
                            lead={<Sigil agentId={id} size="sm" image={assetSrc(agent?.avatar_url)} />}
                            name={name}
                            fact={usedWhen(last_used)}
                            action={
                                <Button size="sm" aria-label={`Forget ${name}’s sign-ins`} onClick={() => setForgetting({ id, name })}>
                                    Forget
                                </Button>
                            }
                        />
                    )
                })}
            </EntryList>
            <ConfirmDialog
                open={forgetting !== null}
                title={`Forget ${forgetting?.name ?? 'this agent'}’s sign-ins?`}
                message="This closes its open browsers and signs it out of every site. Other agents stay signed in. It cannot be undone."
                confirmLabel="Forget"
                busy={busy}
                error={error}
                onConfirm={() => void forget()}
                onCancel={() => {
                    setForgetting(null)
                    setError(undefined)
                }}
            />
        </div>
    )
}
