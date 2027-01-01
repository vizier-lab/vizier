import { Button, EmptyState, EntryList, EntryRow, Icon, iconNames, Notice, Picker, SettingsSection, Sigil, Skeleton, StepBar, type IconName } from '@vizier/design'
import { useEffect, useRef, useState } from 'react'
import { useNavigate } from 'react-router'
import type { AppDetail } from '../api/endpoints/apps'
import { transport } from '../api/transport'
import type { AppFilePreview } from '../api/transport/common'
import { assetSrc } from '../lib/fileUrls'
import { bytes, count } from '../lib/format'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { PageFrame } from '../screens/shared/PageFrame'
import { openImportFile } from '../screens/shell/openImportFile'
import { useAgents } from '../stores/agents'
import { IMPORT_APP_PATH, useAppImport, type HeldApp } from '../stores/appImport'
import { useApps } from '../stores/apps'

const FOOT = 'mt-auto -mb-20 sm:-mb-24'

/** What an app file holds, and who will drive it, before anything of it runs. */
export default function ImportApp() {
    const held = useAppImport((s) => s.held)
    const pending = useAppImport((s) => s.pending)
    const drop = useAppImport((s) => s.drop)
    const navigate = useNavigate()
    const picker = useRef<HTMLInputElement>(null)

    // Let go of once the person is really elsewhere: an effect may also be cleaned up and run again.
    useEffect(
        () => () => {
            setTimeout(() => {
                if (window.location.pathname !== IMPORT_APP_PATH) drop()
            })
        },
        [drop]
    )

    const pick = (label: string) => <Button onClick={() => picker.current?.click()}>{label}</Button>
    return (
        <PageFrame title="Import app" width="column">
            {held.stage === 'ready' ? (
                <Ready key={held.id} held={held} onLeave={() => navigate('/')} />
            ) : held.stage === 'reading' ? (
                <>
                    <p role="status" className="pt-24 type-body text-muted">{`Reading ${held.file.name}…`}</p>
                    <Skeleton variant="lines" lines={5} />
                </>
            ) : held.stage === 'failed' ? (
                <Notice tone="failed" title={`${held.file.name} wasn’t imported`} className="mt-20" actions={pick('Choose another file')}>
                    {held.reason.replace(/[.\s]*$/, '').replace(/^./, (c) => c.toUpperCase())}. Nothing was changed.
                </Notice>
            ) : (
                <EmptyState title="No file chosen" message="An app file exported from Vizier ends in .vzapp." action={pick('Choose a file')} className="my-auto border-transparent!" />
            )}
            <input
                ref={picker}
                type="file"
                hidden
                aria-label="App file to import"
                accept=".vzapp"
                onChange={(e) => {
                    const files = [...(e.target.files ?? [])]
                    e.target.value = ''
                    if (files.length) void openImportFile(files, navigate)
                }}
            />
            <ConfirmDialog
                open={!!pending}
                title="Discard this import?"
                message="Nothing from the file is kept. You’d pick it again to import it."
                confirmLabel="Discard"
                onConfirm={() => pending && void useAppImport.getState().open(pending)}
                onCancel={() => useAppImport.setState({ pending: undefined })}
            />
        </PageFrame>
    )
}

function Mark({ preview }: { preview: AppFilePreview }) {
    if (preview.picture) return <img src={preview.picture} alt="" className="size-24 rounded-md object-cover" />
    if (iconNames.includes(preview.icon as IconName)) return <Icon name={preview.icon as IconName} />
    return <span className="type-ui-medium uppercase">{Array.from(preview.name.trim())[0] ?? '?'}</span>
}

function Ready({ held, onLeave }: { held: Extract<HeldApp, { stage: 'ready' }>; onLeave: () => void }) {
    const { preview, id, file } = held
    const navigate = useNavigate()
    const agents = useAgents((s) => s.agents)
    const [chosen, setChosen] = useState<string>()
    const [picking, setPicking] = useState(false)
    const [query, setQuery] = useState('')
    const [adding, setAdding] = useState(false)
    const [refused, setRefused] = useState<string>()
    const driver = agents.find((a) => a.agent_id === chosen) ?? agents[0]

    const add = async () => {
        const desktop = transport.desktop
        if (!desktop || adding) return
        setAdding(true)
        setRefused(undefined)
        try {
            const app = await desktop.appImport.add<AppDetail>(id, driver?.agent_id)
            await useApps.getState().refresh()
            navigate(`/apps/${app.id}`)
        } catch (e) {
            setRefused(e instanceof Error ? e.message : 'It couldn’t be added.')
            setAdding(false)
        }
    }

    const data = preview.data
    return (
        <>
            <Notice title="Check who gave you this file" className="mt-20">
                Its page runs in a sandbox. Its driver reads the tool descriptions below, and the page can send chat messages after you press something in it.
            </Notice>
            {refused && (
                <Notice tone="failed" title={`${preview.name} wasn’t added`} className="mt-12">
                    {refused.replace(/[.\s]*$/, '')}. Nothing was changed.
                </Notice>
            )}
            <div className="flex min-w-0 flex-col" inert={adding}>
                <SettingsSection title="App">
                    <EntryList aria-label="App">
                        <EntryRow lead={<Mark preview={preview} />} name={preview.name} detail={preview.description || undefined} fact={bytes(file.size)} />
                    </EntryList>
                </SettingsSection>
                {preview.tools.length > 0 && (
                    <SettingsSection title="Tools it offers" description="The driver can call these.">
                        <EntryList aria-label="Tools it offers">
                            {preview.tools.map((tool) => (
                                <EntryRow key={tool.name} mono name={tool.name} detail={tool.description} />
                            ))}
                        </EntryList>
                    </SettingsSection>
                )}
                <SettingsSection title="Data">
                    <EntryList aria-label="Data">
                        <EntryRow
                            lead={<Icon name="database" />}
                            name={data ? `${count(data.rows)} rows, ${count(data.files)} files` : 'None in this file'}
                            detail={data ? 'Added with the app' : 'It starts with empty tables'}
                            fact={data ? bytes(data.bytes) : undefined}
                        />
                    </EntryList>
                </SettingsSection>
                <SettingsSection title="Driver" description="Who builds and runs it.">
                    <EntryList aria-label="Driver">
                        <EntryRow
                            lead={driver ? <Sigil size="sm" agentId={driver.agent_id} image={assetSrc(driver.avatar_url)} /> : <Icon name="agent" />}
                            name={driver?.name ?? 'No driver yet'}
                            detail={driver ? undefined : 'You can choose one once the app is added'}
                            action={
                                agents.length > 1 ? (
                                    <Picker
                                        label="Driver"
                                        align="end"
                                        open={picking}
                                        onOpenChange={setPicking}
                                        trigger={<Button size="sm">Change</Button>}
                                        search={{ placeholder: 'Search agents', value: query, onChange: setQuery, total: agents.length }}
                                        sections={[{ items: agents.filter((a) => a.name.toLowerCase().includes(query.trim().toLowerCase())) }]}
                                        empty="No agent"
                                        getKey={(a) => a.agent_id}
                                        renderItem={(a) => <span className="truncate type-body text-fg">{a.name}</span>}
                                        onSelect={(a) => {
                                            setChosen(a.agent_id)
                                            setPicking(false)
                                        }}
                                    />
                                ) : undefined
                            }
                        />
                    </EntryList>
                </SettingsSection>
            </div>
            <StepBar
                className={FOOT}
                message="Added as a new app, version 1"
                progress={adding ? { label: `Adding ${preview.name}…`, value: null } : undefined}
                backLabel="Cancel"
                onBack={onLeave}
                backDisabled={adding}
                nextLabel="Add app"
                onNext={() => void add()}
                nextDisabled={adding}
                busy={adding}
            />
        </>
    )
}
