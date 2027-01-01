import { Dialog, EntryList, EntryRow, Icon, Switch } from '@vizier/design'
import { useEffect, useRef, useState } from 'react'
import { appExportSummary, saveAppExport, type AppDetail, type AppExportSummary } from '../../api/endpoints/apps'
import { bytes } from '../../lib/format'

type Props = {
    app: AppDetail
    open: boolean
    onClose: () => void
    /** Start with data and files on: what someone keeping a copy before removing the app wants. */
    data?: boolean
}

const reason = (e: unknown) => (e instanceof Error ? e.message : typeof e === 'string' ? e : 'It couldn’t be saved.')

/** Saves the app as one file, and says where it went. */
export function ExportApp({ app, open, onClose, data = false }: Props) {
    const [withData, setWithData] = useState(data)
    const [summary, setSummary] = useState<AppExportSummary>()
    const [failed, setFailed] = useState<string>()
    const [saved, setSaved] = useState<{ folder?: string }>()
    const [saving, setSaving] = useState(false)
    const stop = useRef<AbortController>(undefined)

    useEffect(() => {
        if (!open) return
        let live = true
        setWithData(data)
        setSummary(undefined)
        setFailed(undefined)
        setSaved(undefined)
        appExportSummary(app.id).then(
            (next) => live && setSummary(next),
            (e) => live && setFailed(reason(e))
        )
        return () => {
            live = false
            stop.current?.abort()
        }
    }, [open, app.id, data])

    const save = async () => {
        if (!summary || saving) return
        const mine = (stop.current = new AbortController())
        setSaving(true)
        setFailed(undefined)
        try {
            const result = await saveAppExport(app.id, summary.filename, withData, mine.signal)
            if (result.status === 'saved') setSaved({ folder: result.folder })
        } catch (e) {
            if (!mine.signal.aborted) setFailed(reason(e))
        } finally {
            setSaving(false)
        }
    }

    return (
        <Dialog
            open={open}
            title={`Export ${app.name}`}
            message={saved ? undefined : 'Its page, tools and tables go. Conversations and the driver stay here.'}
            confirmLabel={saved ? 'Done' : failed ? 'Try again' : 'Export'}
            confirmIcon={saved || failed ? undefined : 'upload'}
            confirmDisabled={!summary}
            confirmLoading={saving}
            onConfirm={() => (saved ? onClose() : void save())}
            onCancel={() => (saving ? stop.current?.abort() : onClose())}
        >
            {saved ? (
                <p role="status" className="type-body text-fg">
                    Saved <span className="type-code">{summary?.filename}</span> to {saved.folder ?? 'your downloads'}.
                </p>
            ) : (
                <>
                    <EntryList aria-label="What goes along">
                        <EntryRow
                            lead={<Icon name="database" />}
                            name="Data and files"
                            detail={summary ? `${summary.rows.toLocaleString('en-US')} rows, ${summary.files} files` : undefined}
                            off={!withData || undefined}
                            action={<Switch aria-label="Data and files" checked={withData} disabled={saving} onCheckedChange={setWithData} />}
                        />
                    </EntryList>
                    {summary && (
                        <p className="type-small text-faint">
                            <span className="type-code">{summary.filename}</span>, {bytes(withData ? summary.bytes_with_data : summary.bytes_without_data)}
                            {withData && '. Anyone with the file can read your rows and files.'}
                        </p>
                    )}
                    {failed && (
                        <p role="alert" className="type-small text-failed-text">
                            {failed}
                        </p>
                    )}
                </>
            )}
        </Dialog>
    )
}
