import { Button, CleanupCounts, CleanupKindRow, Dialog, EmptyState, EntryList, Notice, SaveBar, Skeleton } from '@vizier/design'
import { useEffect, useState } from 'react'
import { ApiError } from '../api/client'
import { getCleanup, previewCleanup, runCleanup, saveCleanup, type CleanupPreview, type CleanupRun, type CleanupStatus } from '../api/endpoints/cleanup'
import { DEFAULT_DAYS, day, draftOf, firstRun, isDirty, restarts, settingsOf, skipsOf, triggerOf, validDays, type CleanupDraft, type Kind } from '../lib/cleanup'
import { bytes } from '../lib/format'
import { Section, Sections } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { toast } from '../stores/toasts'

const KINDS: { kind: Kind; name: string; detail: string; daysLabel: string }[] = [
    { kind: 'conversations', name: 'Delete old conversations', detail: 'Quiet chats go; Discord, Telegram and other channels lose older messages', daysLabel: 'Delete after' },
    { kind: 'files', name: 'Remove old files', detail: 'From quiet chats, keeping the messages', daysLabel: 'Remove after' },
]

const message = (e: unknown, fallback: string) => (e instanceof Error && e.message ? e.message : fallback)

export default function SettingsCleanup() {
    const [status, setStatus] = useState<CleanupStatus>()
    const [denied, setDenied] = useState(false)
    const [problem, setProblem] = useState<string>()
    const [draft, setDraft] = useState<CleanupDraft>()
    const [saving, setSaving] = useState(false)
    const [saveError, setSaveError] = useState<string>()
    const [cleaning, setCleaning] = useState(false)

    const load = () =>
        getCleanup().then(
            (s) => {
                setStatus(s)
                setDraft(draftOf(s.settings))
            },
            (e) => (e instanceof ApiError && e.status === 403 ? setDenied(true) : setProblem(message(e, 'Cleanup could not be loaded.')))
        )
    useEffect(() => void load(), [])

    if (denied) {
        return (
            <PageFrame title="Cleanup" width="column">
                <EmptyState icon="shield" title="You can’t use cleanup" message="Your role doesn’t include cleaning up old conversations and files. An administrator can add it to your role." />
            </PageFrame>
        )
    }

    const editable = status?.source === 'settings'
    const dirty = !!(editable && status && draft && isDirty(draft, status.settings))
    const toSave = draft && settingsOf(draft)

    const save = async () => {
        if (!toSave) return
        setSaving(true)
        setSaveError(undefined)
        try {
            const saved = await saveCleanup(toSave)
            setStatus(saved)
            setDraft(draftOf(saved.settings))
            toast.success(toSave.conversations != null || toSave.files != null ? 'Saved. Nothing is deleted today.' : 'Saved. Cleanup is off.')
        } catch (e) {
            setSaveError(message(e, 'The settings could not be saved.'))
        } finally {
            setSaving(false)
        }
    }

    return (
        <PageFrame title="Cleanup" width="column">
            {problem && <Notice className="mb-24" tone="failed" title="Something went wrong">{problem}</Notice>}
            {!status || !draft ? (
                !problem && <Skeleton variant="sections" />
            ) : (
                <>
                    <Sections>
                        <Section title="Automatic" description="Runs every period, starting one full period after it’s turned on.">
                            {!editable ? (
                                <Notice tone="info" title={status.settings.conversations == null && status.settings.files == null ? 'Off. Nothing is deleted.' : 'Set by the server’s configuration file'}>
                                    Under <code className="type-mono-sm">vizier.cleanup</code>. Change it there and restart.
                                </Notice>
                            ) : (
                                !draft.conversations.on &&
                                !draft.files.on && (
                                    <Notice tone="info" title="Off">
                                        Nothing is deleted until you turn one on.
                                    </Notice>
                                )
                            )}
                            <EntryList aria-label="Automatic">
                                {KINDS.map(({ kind, name, detail, daysLabel }) => {
                                    const next = status.next_runs[kind]
                                    const days = validDays(draft[kind].days)
                                    return (
                                        <CleanupKindRow
                                            key={kind}
                                            name={name}
                                            detail={detail}
                                            daysLabel={daysLabel}
                                            days={editable ? (draft[kind].on ? (days ?? DEFAULT_DAYS[kind]) : null) : (status.settings[kind] ?? null)}
                                            draft={draft[kind].days}
                                            invalid={draft[kind].on && days === null}
                                            onChange={editable ? ({ on, draft: text }) => setDraft({ ...draft, [kind]: { on, days: text } }) : undefined}
                                            foot={
                                                restarts(draft, status.settings, kind) ? (
                                                    days !== null && (
                                                        <>
                                                            Nothing is deleted today. First run on <b>{day(firstRun(days))}</b> once you save.
                                                        </>
                                                    )
                                                ) : (
                                                    next && (
                                                        <>
                                                            Next run on <b>{day(next)}</b>
                                                        </>
                                                    )
                                                )
                                            }
                                        />
                                    )
                                })}
                            </EntryList>
                            {!editable && (status.next_runs.conversations || status.next_runs.files) && (
                                <p className="type-small text-muted">
                                    Next run:{' '}
                                    {[status.next_runs.conversations && `conversations on ${day(status.next_runs.conversations)}`, status.next_runs.files && `files on ${day(status.next_runs.files)}`]
                                        .filter(Boolean)
                                        .join(', ')}
                                    .
                                </p>
                            )}
                        </Section>

                        <Section title="Clean up now" description="Once, straight away. The automatic schedule doesn’t move.">
                            {status.running || cleaning ? (
                                <p className="type-ui text-muted" role="status">
                                    Cleaning up. Up to 5 minutes; anything left carries on at the next run.
                                </p>
                            ) : (
                                <p className="type-small text-muted">You’ll see what it removes before anything is deleted.</p>
                            )}
                            <CleanUpNow
                                status={status}
                                busy={status.running || cleaning}
                                onStart={() => setCleaning(true)}
                                onEnd={() => {
                                    setCleaning(false)
                                    void load()
                                }}
                            />
                        </Section>

                        <Section title="Last run">
                            {status.last_run ? <LastRun run={status.last_run} /> : <p className="type-small text-muted">No cleanup has run yet.</p>}
                        </Section>
                    </Sections>

                    {dirty && (
                        <SaveBar
                            className="-mb-20 sm:-mb-24"
                            message={KINDS.some(({ kind }) => restarts(draft, status.settings, kind)) ? 'The countdown starts from when you save.' : 'Cleanup settings changed.'}
                            saving={saving}
                            error={saveError}
                            disabled={!toSave}
                            onSave={() => void save()}
                            onDiscard={() => (setDraft(draftOf(status.settings)), setSaveError(undefined))}
                        />
                    )}
                </>
            )}
        </PageFrame>
    )
}

function LastRun({ run }: { run: CleanupRun }) {
    return (
        <div className="flex flex-col gap-8">
            <p className="type-ui text-fg">
                <b>
                    {day(run.finished_at)}, {new Date(run.finished_at).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' })}
                </b>{' '}
                · {triggerOf(run)}
            </p>
            <RunCounts run={run} label="Last run" />
        </div>
    )
}

function RunCounts({ run, label }: { run: CleanupRun; label: string }) {
    const conv = run.settings.conversations != null
    const files = run.settings.files != null
    return (
        <CleanupCounts
            aria-label={label}
            conversations={conv ? run.conversations_deleted : undefined}
            messages={conv ? run.messages_trimmed : undefined}
            filesCleared={files ? run.conversations_files_cleared : undefined}
            files={run.files_removed}
            filesDetail={run.bytes_freed > 0 ? `${bytes(run.bytes_freed)} freed` : undefined}
            skipped={skipsOf(run)}
            errors={run.errors}
            errorMessages={run.error_messages}
        />
    )
}

type Step = { at: 'closed' } | { at: 'choose' } | { at: 'done'; run: CleanupRun } | { at: 'busy' }

/** The button, the preview with its own periods, and the result. Nothing goes before Delete. */
function CleanUpNow({ status, busy, onStart, onEnd }: { status: CleanupStatus; busy: boolean; onStart: () => void; onEnd: () => void }) {
    const [step, setStep] = useState<Step>({ at: 'closed' })
    const [draft, setDraft] = useState<CleanupDraft>(() => withBothOn(status))
    const [preview, setPreview] = useState<CleanupPreview>()
    const [error, setError] = useState<string>()
    const settings = settingsOf(draft)
    const none = !draft.conversations.on && !draft.files.on

    useEffect(() => {
        if (step.at !== 'choose' || !settings || none) return setPreview(undefined)
        let live = true
        const timer = setTimeout(() => {
            previewCleanup(settings).then(
                (p) => live && setPreview(p),
                (e) => live && setError(message(e, 'The preview could not be made.'))
            )
        }, 250)
        return () => {
            live = false
            clearTimeout(timer)
        }
        // The settings are derived from the draft.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [step.at, draft])

    const nothing = preview && preview.conversations_to_delete + preview.messages_to_trim + preview.conversations_files_to_clear + preview.files_to_remove === 0
    const close = () => setStep({ at: 'closed' })

    const run = async () => {
        if (!settings) return
        close()
        onStart()
        try {
            setStep({ at: 'done', run: await runCleanup(settings) })
        } catch (e) {
            if (e instanceof ApiError && e.code === 'in_progress') setStep({ at: 'busy' })
            else toast.error('Cleanup failed', message(e, 'The cleanup could not run.'))
        } finally {
            onEnd()
        }
    }

    return (
        <>
            <Button
                className="self-start"
                icon="broom"
                disabled={busy}
                onClick={() => {
                    setDraft(withBothOn(status))
                    setError(undefined)
                    setStep({ at: 'choose' })
                }}
            >
                Clean up now…
            </Button>

            <Dialog
                open={step.at === 'choose'}
                tone="danger"
                title="Clean up now"
                confirmLabel="Delete"
                confirmDisabled={!settings || none || !preview || nothing}
                onConfirm={() => void run()}
                onCancel={close}
            >
                <EntryList aria-label="What to clean up">
                    {KINDS.map(({ kind, name }) => {
                        const days = validDays(draft[kind].days)
                        return (
                            <CleanupKindRow
                                key={kind}
                                name={name}
                                daysLabel="Quiet for more than"
                                days={draft[kind].on ? (days ?? DEFAULT_DAYS[kind]) : null}
                                draft={draft[kind].days}
                                invalid={draft[kind].on && days === null}
                                onChange={({ on, draft: text }) => setDraft({ ...draft, [kind]: { on, days: text } })}
                            />
                        )
                    })}
                </EntryList>
                {error && <Notice tone="failed" title={error} />}
                {none ? (
                    <p className="type-small text-muted">Turn on at least one.</p>
                ) : !preview ? (
                    <Skeleton variant="rows" lines={3} />
                ) : nothing ? (
                    <p className="type-small text-muted">Nothing is that old. Nothing would be removed.</p>
                ) : (
                    <>
                        <p className="type-body text-fg">This removes, for good:</p>
                        <CleanupCounts
                            aria-label="Would remove"
                            conversations={settings?.conversations != null ? preview.conversations_to_delete : undefined}
                            messages={settings?.conversations != null ? preview.messages_to_trim : undefined}
                            channels={preview.channels_to_trim}
                            filesCleared={settings?.files != null ? preview.conversations_files_to_clear : undefined}
                            files={preview.files_to_remove}
                            filesDetail={preview.unused_files > 0 ? `${preview.unused_files} of them never kept in a chat` : undefined}
                        />
                        <p className="type-body text-fg">
                            About <b>{bytes(preview.bytes_to_free)}</b> freed. Chats with a reply running, or learning still to do, are left for next time.
                        </p>
                    </>
                )}
            </Dialog>

            <Dialog open={step.at === 'done'} title="Cleaned up" confirmLabel="Done" cancelLabel="Close" onConfirm={close} onCancel={close}>
                {step.at === 'done' && (
                    <>
                        <RunCounts run={step.run} label="Cleaned up" />
                        <p className="type-body text-fg">
                            <b>{bytes(step.run.bytes_freed)}</b> freed.{' '}
                            {status.settings.conversations == null && status.settings.files == null ? 'Automatic cleanup stays off.' : 'The next automatic run hasn’t moved.'}
                        </p>
                    </>
                )}
            </Dialog>

            <Dialog
                open={step.at === 'busy'}
                title="Already cleaning up"
                message="A cleanup is still going. Its result will show under Last run."
                confirmLabel="OK"
                cancelLabel="Close"
                onConfirm={close}
                onCancel={close}
            />
        </>
    )
}

/** The dialog starts from the settings, with a cleanup that is off filled in at its default. */
function withBothOn(status: CleanupStatus): CleanupDraft {
    return {
        conversations: { on: true, days: String(status.settings.conversations ?? DEFAULT_DAYS.conversations) },
        files: { on: true, days: String(status.settings.files ?? DEFAULT_DAYS.files) },
    }
}
