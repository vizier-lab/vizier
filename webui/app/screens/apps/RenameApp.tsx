// The app's name and icon, which its owner gave it and may change (spec 072 frame Q).

import { Dialog, IconPicker, TextField, type IconName } from '@vizier/design'
import { useEffect, useRef, useState } from 'react'
import type { AppDetail } from '../../api/endpoints/apps'
import { iconChoices, renamePatch } from '../../lib/apps/details'
import { useApps } from '../../stores/apps'
import { toast } from '../../stores/toasts'

/** The server's limit on an app's name. */
const MAX_NAME = 60

type Props = {
    app: AppDetail
    open: boolean
    onClose: () => void
}

export function RenameApp({ app, open, onClose }: Props) {
    const update = useApps((s) => s.update)
    const [name, setName] = useState(app.name)
    const [icon, setIcon] = useState<IconName | null>(null)
    const [saving, setSaving] = useState(false)
    const { icons } = iconChoices(app.icon)

    const field = useRef<HTMLDivElement>(null)

    // Every opening starts from the app as it is, ready to type. The dialog has opened by the
    // time this runs, and put the focus on its ×.
    useEffect(() => {
        if (!open) return
        setName(app.name)
        setIcon(iconChoices(app.icon).value)
        field.current?.querySelector('input')?.focus()
    }, [open]) // eslint-disable-line react-hooks/exhaustive-deps

    const save = () => {
        if (!name.trim() || saving) return
        const patch = renamePatch(app, name, icon)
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
            title="Rename app"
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
            <div className="flex flex-col gap-8">
                <span className="type-small-medium text-muted">Icon</span>
                <div className="max-h-300 overflow-y-auto">
                    <IconPicker
                        aria-label="Icon"
                        icons={icons}
                        value={icon}
                        onChange={setIcon}
                        letter={Array.from(name.trim())[0] ?? '?'}
                    />
                </div>
            </div>
        </Dialog>
    )
}
