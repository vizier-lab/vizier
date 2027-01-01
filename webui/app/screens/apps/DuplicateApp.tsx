import { Dialog, EntryList, EntryRow, Icon, Switch, TextField } from '@vizier/design'
import { useEffect, useRef, useState } from 'react'
import { useNavigate } from 'react-router'
import type { AppDetail } from '../../api/endpoints/apps'
import { useApps } from '../../stores/apps'
import { toast } from '../../stores/toasts'

/** The limit on an app's name. */
const MAX_NAME = 60

type Props = {
    app: AppDetail
    open: boolean
    onClose: () => void
}

/** A second app from this one, to try things on without risk. */
export function DuplicateApp({ app, open, onClose }: Props) {
    const navigate = useNavigate()
    const duplicate = useApps((s) => s.duplicate)
    const [name, setName] = useState('')
    const [data, setData] = useState(true)
    const [copying, setCopying] = useState(false)
    const field = useRef<HTMLDivElement>(null)

    useEffect(() => {
        if (!open) return
        setName(`${app.name.slice(0, MAX_NAME - 5)} copy`)
        setData(true)
        setCopying(false)
        field.current?.querySelector('input')?.focus()
    }, [open]) // eslint-disable-line react-hooks/exhaustive-deps

    const copy = () => {
        if (!name.trim() || copying) return
        setCopying(true)
        duplicate(app.id, name.trim(), data)
            .then((made) => {
                onClose()
                navigate(`/apps/${made.id}`)
            })
            .catch((e: unknown) => toast.error("Couldn't duplicate the app", e instanceof Error ? e.message : undefined))
            .finally(() => setCopying(false))
    }

    return (
        <Dialog
            open={open}
            title={`Duplicate ${app.name}`}
            message="A separate app with its own versions. Changing it leaves this one alone."
            confirmLabel="Duplicate"
            confirmDisabled={!name.trim()}
            confirmLoading={copying}
            onConfirm={copy}
            onCancel={onClose}
        >
            <div ref={field}>
                <TextField
                    label="Name"
                    value={name}
                    maxLength={MAX_NAME}
                    autoComplete="off"
                    onChange={(e) => setName(e.target.value)}
                    onKeyDown={(e) => {
                        if (e.key !== 'Enter' || e.nativeEvent.isComposing) return
                        e.preventDefault()
                        copy()
                    }}
                />
            </div>
            <EntryList aria-label="What goes along">
                <EntryRow
                    lead={<Icon name="database" />}
                    name="Data and files"
                    off={!data || undefined}
                    action={<Switch aria-label="Data and files" checked={data} disabled={copying} onCheckedChange={setData} />}
                />
            </EntryList>
        </Dialog>
    )
}
