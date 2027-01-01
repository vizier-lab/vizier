// The app's name and icon, which its owner gave it and may change (spec 072 frame Q).

import { Dialog, TextField } from '@vizier/design'
import { useEffect, useRef, useState } from 'react'
import type { AppDetail } from '../../api/endpoints/apps'
import { lookOf, renamePatch, type Look } from '../../lib/apps/details'
import { useApps } from '../../stores/apps'
import { toast } from '../../stores/toasts'
import { AppLook } from './AppLook'

/** The server's limit on an app's name. */
const MAX_NAME = 60

type Props = {
    app: AppDetail
    open: boolean
    onClose: () => void
}

export function NameAndIcon({ app, open, onClose }: Props) {
    const update = useApps((s) => s.update)
    const [name, setName] = useState(app.name)
    const [look, setLook] = useState<Look>(() => lookOf(app))
    const [saving, setSaving] = useState(false)

    const field = useRef<HTMLDivElement>(null)

    // Every opening starts from the app as it is, ready to type. The dialog has opened by the
    // time this runs, and put the focus on its ×.
    useEffect(() => {
        if (!open) return
        setName(app.name)
        setLook(lookOf(app))
        field.current?.querySelector('input')?.focus()
    }, [open]) // eslint-disable-line react-hooks/exhaustive-deps

    const save = () => {
        if (!name.trim() || saving) return
        const patch = renamePatch(app, name, look)
        if (!patch) return onClose()
        setSaving(true)
        update(app.id, patch)
            .then(onClose)
            .catch((e: unknown) => toast.error("Couldn't rename the app", e instanceof Error ? e.message : undefined))
            .finally(() => setSaving(false))
    }

    return (
        <Dialog
            open={open}
            title="Name and icon"
            confirmLabel="Save"
            confirmDisabled={!name.trim()}
            confirmLoading={saving}
            onConfirm={save}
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
                        save()
                    }}
                />
            </div>
            <AppLook look={look} onChange={setLook} letter={Array.from(name.trim())[0] ?? '?'} />
        </Dialog>
    )
}
