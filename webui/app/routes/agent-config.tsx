import { Button, EmptyState, ExportDialog, Notice, SaveBar, ShareList, Skeleton, type ExportChoice } from '@vizier/design'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useBlocker, useNavigate, useParams, useSearchParams } from 'react-router'
import { ApiError } from '../api/client'
import { exportSummary, saveExport, type ExportSummary } from '../api/endpoints/agentFile'
import { deleteAgent, getAgent, getSharing, updateAgent, updateProfile, updateSharing, type AgentDetail, type ShareView } from '../api/endpoints/agents'
import { listUsers, type UserSummary } from '../api/endpoints/auth'
import { getGrants, setGrant } from '../api/endpoints/integrations'
import { canEditAgent, maySelfManage, usePermissions } from '../lib/access'
import { NO_SELF_MANAGE, type AgentDraft, type SelfManage } from '../lib/agentDraft'
import { configChanged, faceChanged, fromDetail, problems, toInput } from '../lib/agentForm'
import { AgentSettings, foldOf, sectionForTab, sectionOf } from '../screens/agents/settings/AgentSettings'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { PageFrame } from '../screens/shared/PageFrame'
import { useAction } from '../stores/actions'
import { useAgents } from '../stores/agents'
import { toast } from '../stores/toasts'

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b)

/** What Save says it will do: only the config restarts the agent. */
export function saveMessage(name: string, restarts: boolean): string {
    return restarts ? `Saving restarts ${name}. What it is doing now stops.` : `Saving doesn’t restart ${name}.`
}

export default function AgentConfig() {
    const { agentId = '' } = useParams()
    const navigate = useNavigate()
    const [params] = useSearchParams()
    const permissions = usePermissions()

    const [detail, setDetail] = useState<AgentDetail>()
    const [saved, setSaved] = useState<AgentDraft>()
    const [draft, setDraft] = useState<AgentDraft>()
    const [canManageGrants, setCanManageGrants] = useState(false)
    const [error, setError] = useState<string>()
    const [saveError, setSaveError] = useState<string>()
    const [saving, setSaving] = useState(false)
    const [deleting, setDeleting] = useState(false)
    const [reveal, setReveal] = useState<{ fold: string; at: number }>()
    const leaving = useRef(false)

    const load = useCallback(() => {
        setDetail(undefined)
        setDraft(undefined)
        Promise.all([getAgent(agentId), getGrants(agentId).catch(() => undefined)]).then(
            ([d, grants]) => {
                const selfManage: SelfManage = grants
                    ? { addon: !!grants.grants.addon?.on, channel: !!grants.grants.channel?.on, mcp: !!grants.grants.mcp?.on }
                    : { ...NO_SELF_MANAGE }
                const loaded: AgentDraft = { form: fromDetail(d), idEdited: true, addons: [], selfManage, origin: 'custom' }
                setDetail(d)
                setCanManageGrants(!!grants?.can_manage)
                setSaved(loaded)
                setDraft(loaded)
            },
            (e) => setError(e instanceof Error ? e.message : 'The agent could not be loaded.')
        )
    }, [agentId])
    useEffect(load, [load])

    const form = draft?.form
    const dirty = !!draft && !!saved && !same(draft, saved)
    const restarts = !!form && !!saved && configChanged(form, saved.form)
    const errors = useMemo(() => (form ? problems(form, 'all', true) : {}), [form])

    // `?tab=` from older links scrolls to the section that holds it now.
    const target = sectionForTab(params.get('tab'))
    useEffect(() => {
        if (!target || !draft) return
        if (target === 'advanced') setReveal({ fold: 'advanced', at: Date.now() })
        requestAnimationFrame(() => document.getElementById(target)?.scrollIntoView({ block: 'start' }))
    }, [target, !!draft]) // eslint-disable-line react-hooks/exhaustive-deps

    // Leaving with unsaved changes asks first, in the app and in the browser.
    const blocker = useBlocker(() => dirty && !leaving.current)
    useEffect(() => {
        const warn = (e: BeforeUnloadEvent) => {
            if (dirty) e.preventDefault()
        }
        window.addEventListener('beforeunload', warn)
        return () => window.removeEventListener('beforeunload', warn)
    }, [dirty])

    const save = async () => {
        if (!draft || !saved || !detail) return
        const first = Object.keys(errors)[0]
        if (first) {
            const fold = foldOf(first)
            if (fold) setReveal({ fold, at: Date.now() })
            requestAnimationFrame(() => document.getElementById(sectionOf(first))?.scrollIntoView({ block: 'start', behavior: 'smooth' }))
            return
        }
        setSaving(true)
        setSaveError(undefined)
        try {
            // Only the config rebuilds the agent; the face and self-management are written alone.
            const result = configChanged(draft.form, saved.form) ? await updateAgent(toInput(draft.form, detail)) : undefined
            if (faceChanged(draft.form, saved.form)) await updateProfile(agentId, { ...draft.form.profile, avatar_url: draft.form.avatarUrl || null })
            for (const family of ['addon', 'channel', 'mcp'] as const) {
                if (draft.selfManage[family] !== saved.selfManage[family]) await setGrant(agentId, family, draft.selfManage[family])
            }
            toast.success('Saved', result?.warnings?.[0]?.message)
            await useAgents.getState().refresh()
            load()
        } catch (e) {
            // A config that can't start is refused and the agent keeps its previous one.
            setSaveError(e instanceof ApiError || e instanceof Error ? e.message : 'The change was refused.')
        } finally {
            setSaving(false)
        }
    }

    if (error) return <PageFrame title="Config"><EmptyState kind="error" title="Config" message={error} /></PageFrame>
    if (!form || !detail || !draft) {
        return (
            <PageFrame title="Config" width="narrow">
                <Skeleton className="h-40" />
                <Skeleton className="h-40" />
            </PageFrame>
        )
    }

    const maySelf = maySelfManage(permissions) && canManageGrants

    return (
        <PageFrame title="Config" meta={`${form.name} · @${form.agentId}`} width="narrow">
            {saveError && (
                <Notice tone="failed" title="The change was refused. The agent keeps running on its previous settings.">
                    {saveError}
                </Notice>
            )}

            <AgentSettings
                mode="edit"
                draft={draft}
                onDraft={setDraft}
                errors={errors}
                canChangeFace={!detail.access || canEditAgent(detail)}
                maySelfManage={maySelf}
                selfManageReadOnly={!maySelf}
                reveal={reveal}
                sharing={<Sharing agentId={agentId} />}
                exporting={<Export agentId={agentId} name={form.name} />}
                remove={
                    <button type="button" className="rounded-xs type-ui-medium text-failed-text hover:underline hover:underline-offset-2" onClick={() => setDeleting(true)}>
                        Delete {form.name}
                    </button>
                }
            />

            {dirty && (
                <SaveBar
                    className="-mb-20 sm:-mb-24"
                    message={saveMessage(form.name, restarts)}
                    saving={saving}
                    onSave={() => void save()}
                    onDiscard={() => (setDraft(saved), setSaveError(undefined))}
                />
            )}

            <ConfirmDialog
                open={blocker.state === 'blocked'}
                title="Leave without saving?"
                message={`Your changes to ${form.name} haven’t been saved.`}
                confirmLabel="Leave"
                onConfirm={() => blocker.proceed?.()}
                onCancel={() => blocker.reset?.()}
            />

            <ConfirmDialog
                open={deleting}
                title={`Delete ${form.name}?`}
                message="These are removed with it, and this can’t be undone:"
                removes={['Its memory bundles and documents', 'Its tasks, skills and Core history', 'Its conversations and files', 'Its channel, addon and MCP connections']}
                confirmWord={agentId}
                confirmLabel={`Delete ${form.name}`}
                onConfirm={async () => {
                    try {
                        await deleteAgent(agentId)
                        await useAgents.getState().refresh()
                        toast.success(`${form.name} deleted`)
                        leaving.current = true
                        navigate('/')
                    } catch (e) {
                        setDeleting(false)
                        toast.error('Couldn’t delete the agent', e instanceof Error ? e.message : undefined)
                    }
                }}
                onCancel={() => setDeleting(false)}
            />
        </PageFrame>
    )
}

/** Who else can use the agent, and how much of it. Saved at once: sharing doesn't rebuild the agent. */
function Sharing({ agentId }: { agentId: string }) {
    const [shares, setShares] = useState<ShareView[]>()
    const [users, setUsers] = useState<UserSummary[]>([])
    const [problem, setProblem] = useState<string>()

    useEffect(() => {
        getSharing(agentId).then((s) => setShares(s.shares ?? []), (e) => setProblem(e instanceof Error ? e.message : 'Sharing could not be loaded.'))
        listUsers().then(setUsers, () => setUsers([]))
    }, [agentId])

    const nameOf = (s: ShareView) => s.username ?? users.find((u) => u.user_id === s.user_id)?.username ?? s.user_id
    const idOf = (name: string) => shares?.find((s) => nameOf(s) === name)?.user_id ?? name
    const change = async (change: Parameters<typeof updateSharing>[1]) => {
        try {
            setShares((await updateSharing(agentId, change)).shares ?? [])
        } catch (e) {
            toast.error('Couldn’t change sharing', e instanceof Error ? e.message : undefined)
        }
    }

    if (problem) return <Notice tone="failed">{problem}</Notice>
    if (!shares) return <Skeleton className="h-40" />
    return (
        <ShareList
            people={shares.map((s) => ({ name: nameOf(s), preset: s.preset, note: unavailableNote(s.unavailable) }))}
            onRemove={(name) => void change({ remove: [idOf(name)] })}
            onPresetChange={(name, preset) => void change({ set: [{ user_id: idOf(name), preset }] })}
            onShare={(username, preset) => {
                const user = users.find((u) => u.username.toLowerCase() === username.trim().toLowerCase())
                if (!user) return toast.error(`No one is called ${username}`)
                void change(preset === 'chat' ? { add: [user.user_id] } : { set: [{ user_id: user.user_id, preset }] })
            }}
        />
    )
}

const UNAVAILABLE: Record<string, string> = {
    model_override: 'choosing a model',
    share_conversations: 'sharing conversations',
}

/** "Their role doesn't allow choosing a model, so that part has no effect." */
function unavailableNote(grants: string[] | undefined): string | undefined {
    const parts = (grants ?? []).map((g) => UNAVAILABLE[g] ?? g)
    if (!parts.length) return undefined
    return `Their role doesn’t allow ${parts.join(' or ')}, so that part has no effect.`
}

/** Export…: the dialog loads its counts when it opens, and the download starts once the file is made. */
function Export({ agentId, name }: { agentId: string; name: string }) {
    // `?export=1`: asked for from another page.
    const [params] = useSearchParams()
    const [open, setOpen] = useState(params.get('export') === '1')
    useAction('export-agent', { title: `Export ${name}…`, run: () => setOpen(true) })
    const [summary, setSummary] = useState<ExportSummary>()
    const [packing, setPacking] = useState(false)

    useEffect(() => {
        if (!open) return
        let live = true
        setSummary(undefined)
        exportSummary(agentId)
            .then((s) => live && setSummary(s))
            .catch((e) => {
                if (!live) return
                setOpen(false)
                toast.error('Couldn’t export the agent', e instanceof Error ? e.message : undefined)
            })
        return () => {
            live = false
        }
    }, [open, agentId])

    const run = async (choice: ExportChoice) => {
        setPacking(true)
        try {
            await saveExport(agentId, name, choice)
        } catch (e) {
            toast.error('Couldn’t export the agent', e instanceof Error ? e.message : undefined)
        } finally {
            setPacking(false)
            setOpen(false)
        }
    }

    return (
        <>
            <div>
                <Button icon="download" onClick={() => setOpen(true)}>
                    Export…
                </Button>
            </div>
            <p className="type-small text-muted">Choose what goes with it before anything is saved.</p>
            <ExportDialog
                open={open}
                agentName={name}
                agentId={agentId}
                packing={packing}
                facts={
                    summary && {
                        parts: summary.parts,
                        schedules: summary.schedules,
                        triggers: summary.triggers,
                        integrations: summary.integrations,
                        secrets: summary.secrets,
                        historyAllowed: summary.history_allowed,
                        historyReason: summary.history_reason ? 'Your role can’t share conversations' : undefined,
                        otherAuthors: summary.other_authors,
                    }
                }
                onExport={(choice) => void run(choice)}
                onCancel={() => setOpen(false)}
            />
        </>
    )
}
