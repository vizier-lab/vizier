// Removing an app asks first and names what is lost (spec 072 frame R, FR-034).

import { Button, Dialog } from '@vizier/design'
import { useState } from 'react'
import { useNavigate } from 'react-router'
import type { AppDetail } from '../../api/endpoints/apps'
import { removalMessage } from '../../lib/apps/details'
import { useApps } from '../../stores/apps'
import { toast } from '../../stores/toasts'

type Props = {
    app: AppDetail
    open: boolean
    onClose: () => void
    /** Keep a copy first; nothing is removed. */
    onExport: () => void
}

export function RemoveApp({ app, open, onClose, onExport }: Props) {
    const navigate = useNavigate()
    const remove = useApps((s) => s.remove)
    const [removing, setRemoving] = useState(false)

    const confirm = () => {
        if (removing) return
        setRemoving(true)
        remove(app.id)
            // The app's page is gone with it.
            .then(() => navigate('/', { replace: true }))
            .catch((e: unknown) => {
                setRemoving(false)
                toast.error("Couldn't remove the app", e instanceof Error ? e.message : undefined)
            })
    }

    return (
        <Dialog
            open={open}
            tone="danger"
            title={`Remove ${app.name}?`}
            message={removalMessage(app)}
            confirmLabel="Remove app"
            confirmLoading={removing}
            onConfirm={confirm}
            onCancel={onClose}
        >
            {!app.draft && (
                <Button icon="upload" className="self-start" disabled={removing} onClick={onExport}>
                    Export first
                </Button>
            )}
        </Dialog>
    )
}
