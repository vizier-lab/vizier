// The app's data as its owner sees it (spec 071 frame N, FR-018b): its tables and how many rows
// each holds, and the whole database as a file. Read-only: changing data is the page's and the
// driver's job.

import { Button, Dialog, Skeleton, Table, TableRow } from '@vizier/design'
import { useEffect, useState } from 'react'
import { appDatabasePath, appTables, type AppDetail, type AppTable } from '../../api/endpoints/apps'
import { transport } from '../../api/transport'
import { fileSize } from '../../lib/upload'
import { toast } from '../../stores/toasts'

type Props = {
    app: AppDetail
    open: boolean
    onClose: () => void
}

export function Tables({ app, open, onClose }: Props) {
    const [tables, setTables] = useState<AppTable[] | null>(null)
    const [failed, setFailed] = useState<string | null>(null)
    const [saving, setSaving] = useState(false)

    useEffect(() => {
        if (!open) return
        let alive = true
        setTables(null)
        setFailed(null)
        appTables(app.id)
            .then((list) => alive && setTables(list ?? []))
            .catch((e: unknown) => alive && setFailed(e instanceof Error ? e.message : String(e)))
        return () => {
            alive = false
        }
    }, [open, app.id])

    const download = () => {
        setSaving(true)
        transport
            .saveFile(appDatabasePath(app.id), `${app.name.replace(/[^\p{L}\p{N} _-]+/gu, '').trim() || 'app'}.sqlite`)
            .catch((e: unknown) => toast.error("Couldn't download the database", e instanceof Error ? e.message : undefined))
            .finally(() => setSaving(false))
    }

    return (
        <Dialog open={open} title={`${app.name} data`} confirmLabel="" onConfirm={onClose} onCancel={onClose}>
            <p className="m-0 type-mono-xs text-faint">
                Its own database · {fileSize(app.database_bytes)} · only this app uses it
            </p>
            {failed ? (
                <p role="alert" className="m-0 type-small text-failed-text">
                    Couldn&apos;t read the tables: {failed}
                </p>
            ) : !tables ? (
                <Skeleton variant="lines" lines={3} />
            ) : tables.length === 0 ? (
                <p className="m-0 type-small text-muted">No tables yet.</p>
            ) : (
                <div className="max-h-360 overflow-y-auto">
                    <Table label="Tables" columns={[{ label: 'Table' }, { label: 'Rows', width: 96, align: 'end' }]}>
                        {tables.map((table) => (
                            <TableRow
                                key={table.name}
                                endAligned={[1]}
                                cells={[table.name, <span className="type-mono-sm">{table.rows}</span>]}
                            />
                        ))}
                    </Table>
                </div>
            )}
            <div className="flex justify-end">
                <Button variant="primary" loading={saving} onClick={download}>
                    Download database
                </Button>
            </div>
        </Dialog>
    )
}
