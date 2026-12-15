import { useCallback, useEffect, useState } from 'react'
import { listInstallKinds, setInstallKind, type InstallKind } from '../../../api/endpoints/installIntegrations'
import { onlyGlobalQuestion, turnOffQuestion } from '../../../lib/installIntegrations'
import { toast } from '../../../stores/toasts'

/** What the install allows. A switch moves at once, and back if the change was not saved. */
export function useInstallKinds(enabled: boolean) {
    const [kinds, setKinds] = useState<InstallKind[]>()
    const [failed, setFailed] = useState(false)
    const [saving, setSaving] = useState<string[]>([])

    const load = useCallback(async () => {
        setFailed(false)
        try {
            setKinds(await listInstallKinds())
        } catch {
            setFailed(true)
        }
    }, [])
    useEffect(() => {
        if (enabled) void load()
    }, [enabled, load])

    const put = (kind: InstallKind) => setKinds((all) => all?.map((k) => (k.id === kind.id ? kind : k)))

    const save = async (kind: InstallKind, on: boolean) => {
        setSaving((s) => [...s, kind.id])
        put({ ...kind, on })
        try {
            put(await setInstallKind(kind.id, on))
        } catch (e) {
            put(kind)
            toast.error(`${kind.id === 'mcp' ? 'The setting' : kind.name} was not changed`, e instanceof Error ? e.message : undefined)
        } finally {
            setSaving((s) => s.filter((id) => id !== kind.id))
        }
    }

    return { kinds, failed, reload: load, save, isSaving: (id: string) => saving.includes(id) }
}

/** What to ask before this switch moves; turning on never asks. */
export const questionFor = (kind: InstallKind, on: boolean) => (on ? null : kind.id === 'mcp' ? onlyGlobalQuestion(kind) : turnOffQuestion(kind))
