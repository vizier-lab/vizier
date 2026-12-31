import { Button, CodeBlock, DiffView, EntryRow, IconButton, KeyValueList, Notice, SettingsFold, Skeleton, Switch } from '@vizier/design'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useNavigate, useParams } from 'react-router'
import { ApiError } from '../api/client'
import {
    deleteFunction,
    diffFunction,
    getFunction,
    listFunctionVersions,
    rollbackFunction,
    setFunctionEnabled,
    type FunctionDetail,
    type FunctionDiff,
    type FunctionVersion,
} from '../api/endpoints/functions'
import { canManageFunctions, useAgentAllows } from '../lib/access'
import { relativeTime } from '../lib/format'
import { authorLabel, fieldCount, isOutOfDate, missingCalls, nameTaken, problemText, problemsOf, schemaText } from '../lib/functions'
import { highlightCode } from '../lib/highlight'
import { journalLink } from '../lib/learning'
import { useReturnTo } from '../lib/returnTo'
import { diffLines } from '../lib/revisions'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { DeleteSection, Group, PageEmpty, Section, Sections } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { useAgents } from '../stores/agents'
import { toast } from '../stores/toasts'

const messageOf = (e: unknown, fallback: string) => (e instanceof Error && e.message ? e.message : fallback)

/** One function: its script, its history, and the rest folded.
 * People who can manage the agent's functions switch, edit, roll back and delete it. */
export default function FunctionPage() {
    const { agentId = '', name = '' } = useParams()
    const navigate = useNavigate()
    const seesLearning = useAgentAllows(agentId, 'edit_config')
    const up = useReturnTo(`/${agentId}/functions`)
    const top = useRef<HTMLDivElement>(null)
    const agent = useAgents((s) => s.agents.find((a) => a.agent_id === agentId))
    const canEdit = agent ? canManageFunctions(agent) : false
    const agentName = agent?.name
    const [fn, setFn] = useState<FunctionDetail | null>(null)
    const [missing, setMissing] = useState(false)
    const [versions, setVersions] = useState<FunctionVersion[] | null>(null)
    const [compare, setCompare] = useState<number | null>(null)
    const [diff, setDiff] = useState<FunctionDiff | null>(null)
    const [deleting, setDeleting] = useState(false)
    const [deleteBusy, setDeleteBusy] = useState(false)

    const load = useCallback(() => {
        getFunction(agentId, name).then(setFn, (e) => {
            if (e instanceof ApiError && e.status === 404) setMissing(true)
            else toast.error('Couldn’t load the function', messageOf(e, ''))
        })
        listFunctionVersions(agentId, name).then(
            (v) => setVersions(v.versions),
            () => setVersions([])
        )
    }, [agentId, name])

    useEffect(load, [load])

    // The diff of the chosen version against the current one.
    useEffect(() => {
        if (!fn || compare === null || compare === fn.current_version) {
            setDiff(null)
            return
        }
        setDiff(null)
        let live = true
        diffFunction(agentId, fn.id, compare, fn.current_version).then(
            (d) => live && setDiff(d),
            (e) => {
                if (!live) return
                setCompare(null)
                toast.error('Couldn’t compare the versions', messageOf(e, ''))
            }
        )
        return () => {
            live = false
        }
    }, [agentId, fn, compare])

    const restore = async (version: number) => {
        if (!fn) return
        try {
            const saved = await rollbackFunction(agentId, fn.id, version, fn.current_version)
            toast.success(`Version ${version} restored as version ${saved.version}`)
            setCompare(null)
            load()
        } catch (e) {
            if (isOutOfDate(e)) {
                toast.error('The function changed', 'It was reloaded; restore again if you still want to.')
                load()
            } else {
                toast.error('Couldn’t restore that version', problemsOf(e).map(problemText).join(' '))
            }
        }
    }

    const toggle = async (enabled: boolean) => {
        if (!fn) return
        try {
            await setFunctionEnabled(agentId, fn.id, enabled)
            load()
        } catch (e) {
            toast.error(`Couldn’t switch it ${enabled ? 'on' : 'off'}`, messageOf(e, ''))
        }
    }

    const remove = async () => {
        if (!fn) return
        setDeleteBusy(true)
        try {
            await deleteFunction(agentId, fn.id)
            toast.success('Function deleted')
            navigate(`/${agentId}/functions`)
        } catch (e) {
            toast.error('Couldn’t delete the function', messageOf(e, ''))
        } finally {
            setDeleteBusy(false)
            setDeleting(false)
        }
    }

    const scriptTokens = useMemo(() => (fn ? highlightCode(fn.script, 'python') : undefined), [fn])
    const schemaTokens = useMemo(() => (fn ? highlightCode(schemaText(fn.input_schema), 'json') : undefined), [fn])

    const back = { href: up, label: 'Functions' }
    if (missing) {
        return (
            <PageFrame title={name} back={back} width="column">
                <PageEmpty kind="error" title="This function isn’t there" message="It may have been deleted or renamed. Every function is listed on Functions." />
            </PageFrame>
        )
    }

    const gone = missingCalls(fn?.needs_attention)
    const pick = (version: number | null) => {
        setCompare(version)
        // Version rows are under the script they change: bring it back into view.
        if (version !== null) top.current?.scrollIntoView({ block: 'end', behavior: 'smooth' })
    }
    const fields = fieldCount(fn?.input_schema)
    return (
        <PageFrame
            width="column"
            back={back}
            title={fn?.call_as ?? name}
            actions={
                fn &&
                canEdit && (
                    <>
                        <label className="flex items-center gap-8 type-ui text-muted">
                            <Switch checked={fn.enabled} aria-label="On" onCheckedChange={(on) => void toggle(on)} />
                            {fn.enabled ? 'On' : 'Off'}
                        </label>
                        <Button icon="pencil" onClick={() => navigate(`/${agentId}/functions/${encodeURIComponent(fn.name)}/edit`)}>
                            Edit
                        </Button>
                    </>
                )
            }
        >
            <div ref={top} />
            {!fn ? (
                <Skeleton variant="prose" />
            ) : (
                <>
                    <div className="flex flex-col gap-12 not-empty:pb-8">
                        {!fn.enabled && (
                            <Notice tone="info" title="Switched off">
                                {fn.disabled_by ? `${authorLabel(fn.disabled_by, agentName)} switched it off. ` : ''}The agent can’t call it until it is switched on.
                            </Notice>
                        )}
                        {nameTaken(fn.needs_attention) && (
                            <Notice tone="failed" title="Its name is taken">
                                A tool attached after it has the name {fn.name}, so the agent can’t call this function until it is renamed.
                            </Notice>
                        )}
                        {gone.length > 0 && (
                            <Notice tone="failed" title={`It calls ${gone.join(', ')}, which ${agentName ?? 'the agent'} no longer has.`}>
                                A call fails at that step.
                            </Notice>
                        )}
                    </div>
                    <Sections>
                        {compare === null ? (
                            <Section title="Script" description={fn.description}>
                                <CodeBlock code={fn.script} tokens={scriptTokens} language="python" filename={`${fn.name}.py`} lineNumbers />
                            </Section>
                        ) : (
                            <Section title="What changed" description={`From version ${compare} to ${fn.current_version}, the current one.`}>
                                <div className="flex items-center gap-8">
                                    <Button size="sm" onClick={() => pick(null)}>
                                        Show the script
                                    </Button>
                                    {canEdit && (
                                        <Button size="sm" icon="restore" onClick={() => void restore(compare)}>
                                            Restore version {compare}
                                        </Button>
                                    )}
                                </div>
                                {diff ? <Diff diff={diff} /> : <Skeleton variant="lines" lines={8} />}
                            </Section>
                        )}
                        <Section title="History" description={versions && versions.length > 1 ? (canEdit ? 'Pick one to compare or restore.' : 'Pick one to compare.') : undefined}>
                            {versions === null ? (
                                <Skeleton variant="rows" lines={3} />
                            ) : (
                                <Group
                                    label="History"
                                    items={versions}
                                    render={(v) => {
                                        const current = v.version === fn.current_version
                                        const why = seesLearning
                                            ? journalLink(agentId, { entry: v.learning_entry_id, cycle: v.author.kind === 'dream' ? v.author.dream_cycle_id : undefined })
                                            : undefined
                                        return (
                                            <EntryRow
                                                key={v.version}
                                                name={`Version ${v.version}`}
                                                detail={[authorLabel(v.author, agentName), v.trigger === 'rollback' && v.restored_from && `restored version ${v.restored_from}`, v.reason && `“${v.reason}”`].filter(Boolean).join(', ')}
                                                fact={current ? 'Current' : relativeTime(v.at)}
                                                selected={compare === v.version}
                                                onSelect={current ? undefined : () => pick(v.version)}
                                                action={why && <IconButton size="sm" variant="ghost" icon="notebook-pen" aria-label={why.label} title={why.label} onClick={() => navigate(why.href)} />}
                                            />
                                        )
                                    }}
                                />
                            )}
                        </Section>
                        <Section title="Details">
                            <div className="-my-8 flex flex-col">
                                <SettingsFold label="Input" summary={fields === 1 ? '1 field' : `${fields} fields`}>
                                    <CodeBlock code={schemaText(fn.input_schema)} tokens={schemaTokens} language="json" filename="input.schema.json" />
                                    {fn.output_description && <KeyValueList items={[{ label: 'Returns', value: fn.output_description }]} />}
                                </SettingsFold>
                                <SettingsFold label="Calls and callers" summary={`${fn.calls.length} and ${fn.callers.length}`}>
                                    <KeyValueList
                                        items={[
                                            { label: 'Calls', value: <Names names={fn.calls} none="No other tools" /> },
                                            { label: 'Called by', value: <Names names={fn.callers} none="No other function" /> },
                                        ]}
                                    />
                                </SettingsFold>
                                <SettingsFold label="About" summary={fn.last_called_at ? `Last called ${relativeTime(fn.last_called_at)}` : 'Never called'}>
                                    <KeyValueList
                                        items={[
                                            { label: 'Call as', value: <span className="type-mono-sm">{fn.call_as}(input)</span> },
                                            { label: 'Category', value: fn.category },
                                            { label: 'Made by', value: authorLabel(versions?.at(-1)?.author ?? fn.author, agentName) },
                                            ...(versions && versions.length > 1 ? [{ label: 'Last edited by', value: authorLabel(fn.author, agentName) }] : []),
                                            { label: 'Uses a model', value: fn.model_backed ? 'Yes' : 'No' },
                                        ]}
                                    />
                                </SettingsFold>
                            </div>
                        </Section>
                        {canEdit && <DeleteSection what="All its versions go with it." onClick={() => setDeleting(true)}>Delete function</DeleteSection>}
                    </Sections>
                </>
            )}

            <ConfirmDialog
                open={deleting}
                title={`Delete ${fn?.call_as ?? 'function'}?`}
                removes={[
                    `The function and its ${fn?.current_version === 1 ? 'version' : `${fn?.current_version ?? ''} versions`}`,
                    ...(fn?.callers ?? []).map((c) => `${c} calls it and will need attention`),
                ]}
                message="The deletion stays in the agent’s activity."
                confirmLabel="Delete function"
                busy={deleteBusy}
                onConfirm={() => void remove()}
                onCancel={() => setDeleting(false)}
            />
        </PageFrame>
    )
}

/** Everything that differs between two versions. */
function Diff({ diff }: { diff: FunctionDiff }) {
    const same = !diff.category && diff.script.hunks.length + diff.description.hunks.length + diff.input_schema.hunks.length === 0
    return (
        <>
            {diff.category && (
                <p className="type-small text-muted">
                    Moved from {diff.category.from} to {diff.category.to}.
                </p>
            )}
            {diff.script.hunks.length > 0 && <DiffView variant="code" title="script" lines={diffLines(diff.script)} />}
            {diff.description.hunks.length > 0 && <DiffView title="description" lines={diffLines(diff.description)} />}
            {diff.input_schema.hunks.length > 0 && <DiffView variant="code" title="input schema" lines={diffLines(diff.input_schema)} />}
            {same && <p className="type-small text-muted">Nothing the page shows changed between these versions.</p>}
        </>
    )
}

/** The functions or tools on one side of a call, as code names. */
const Names = ({ names, none }: { names: string[]; none: string }) => (names.length ? <span className="type-mono-sm break-words">{names.join(', ')}</span> : none)
