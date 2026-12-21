// The app's versions, opened from the app menu's Versions row (spec 072 frame M): newest first,
// who saved each and whether it was verified. Running another one asks first and never touches data.

import { Button, Dialog, Floating, Skeleton, useDismiss } from '@vizier/design'
import { useEffect, useRef, useState, type RefObject } from 'react'
import { appVersions, type AppVersionSummary } from '../../api/endpoints/apps'
import { describeVersion } from '../../lib/apps/versions'
import { useAgents } from '../../stores/agents'
import { useApps } from '../../stores/apps'
import { toast } from '../../stores/toasts'

/** The server's page of versions; older ones are read on request. */
const PAGE = 100

type Props = {
    appId: string
    /** The running version, so the list re-reads when it changes. */
    current: number
    /** The clock button. */
    anchor: RefObject<HTMLElement | null>
    open: boolean
    onClose: () => void
}

export function VersionHistory({ appId, current, anchor, open, onClose }: Props) {
    const panel = useRef<HTMLDivElement>(null)
    const agents = useAgents((s) => s.agents)
    const runVersion = useApps((s) => s.runVersion)
    const [versions, setVersions] = useState<AppVersionSummary[] | null>(null)
    const [failed, setFailed] = useState<string | null>(null)
    const [older, setOlder] = useState(false)
    const [asking, setAsking] = useState<number | null>(null)
    const [running, setRunning] = useState(false)

    useDismiss(open && asking === null, onClose, panel, anchor)

    useEffect(() => {
        if (!open) return
        let alive = true
        setFailed(null)
        appVersions(appId)
            .then((list) => {
                if (!alive) return
                setVersions(list ?? [])
                setOlder((list ?? []).length === PAGE)
            })
            .catch((e: unknown) => {
                if (alive) setFailed(e instanceof Error ? e.message : String(e))
            })
        return () => {
            alive = false
        }
    }, [open, appId, current])

    const loadOlder = () => {
        const last = versions?.[versions.length - 1]
        if (!last) return
        void appVersions(appId, last.version).then((list) => {
            setVersions((held) => [...(held ?? []), ...(list ?? [])])
            setOlder((list ?? []).length === PAGE)
        })
    }

    const run = () => {
        if (asking === null) return
        setRunning(true)
        runVersion(appId, asking)
            .then(() => {
                setAsking(null)
                onClose()
            })
            .catch((e: unknown) => toast.error("Couldn't run that version", e instanceof Error ? e.message : undefined))
            .finally(() => setRunning(false))
    }

    const nameOf = (id: string) => agents.find((a) => a.agent_id === id)?.name ?? id

    if (!open) return null
    return (
        <>
            <Floating anchor={anchor} align="end" width={320}>
                <div
                    ref={panel}
                    role="dialog"
                    aria-label="Versions"
                    className="flex max-h-[60vh] flex-col overflow-hidden rounded-lg border border-border-strong surface-float shadow-popover"
                >
                    <div className="flex flex-col gap-4 border-b border-border px-16 py-14">
                        <span className="type-ui-medium text-fg">Versions</span>
                        <span className="type-mono-xs text-faint">Running an earlier one keeps your data</span>
                    </div>
                    <div className="min-h-0 overflow-y-auto p-6">
                        {failed ? (
                            <p role="alert" className="m-0 px-10 py-8 type-small text-failed-text">
                                Couldn&apos;t load the versions: {failed}
                            </p>
                        ) : versions === null ? (
                            <Skeleton className="mx-10 my-8 h-32" />
                        ) : (
                            <ul className="m-0 flex list-none flex-col p-0">
                                {versions.map((v) => {
                                    const line = describeVersion(v, nameOf)
                                    return (
                                        <li key={v.version} className={`flex items-center gap-10 rounded-md px-10 py-8 ${v.current ? 'bg-select text-on-select' : ''}`}>
                                            <span className="flex min-w-0 flex-1 flex-col gap-4">
                                                <span className="type-ui-medium text-fg">Version {v.version}</span>
                                                <span className="flex items-center gap-6 truncate type-mono-xs text-faint">
                                                    {line.problems && <span aria-hidden className="size-6 shrink-0 rounded-pill bg-retrying" />}
                                                    <span className="truncate">{line.text}</span>
                                                </span>
                                            </span>
                                            {v.current ? (
                                                <span className="flex items-center gap-6 type-mono-xs text-soft">
                                                    <span aria-hidden className="size-6 rounded-pill bg-live" />
                                                    Running
                                                </span>
                                            ) : (
                                                <Button size="sm" aria-label={`Run version ${v.version}`} onClick={() => setAsking(v.version)}>
                                                    Run
                                                </Button>
                                            )}
                                        </li>
                                    )
                                })}
                            </ul>
                        )}
                        {older && (
                            <Button variant="ghost" size="sm" className="w-full" onClick={loadOlder}>
                                Load older
                            </Button>
                        )}
                    </div>
                </div>
            </Floating>
            <Dialog
                open={asking !== null}
                title={`Run version ${asking ?? ''}?`}
                message="The app shows that version. Your data stays as it is."
                confirmLabel="Run"
                confirmLoading={running}
                onConfirm={run}
                onCancel={() => setAsking(null)}
            />
        </>
    )
}
