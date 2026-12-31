import { useCallback, useEffect, useState } from 'react'
import { getPolicy, listInstallKinds, setInstallKind, setPolicy, type InstallKind } from '../../../api/endpoints/installIntegrations'
import { liftQuestion, onlyGlobalQuestion, turnOffQuestion } from '../../../lib/installIntegrations'
import { withAvailability, type Availability } from '../../../lib/policy'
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

    /** Off, or which way agents have it. Its settings stay as they are. */
    const give = async (kind: InstallKind, availability: Availability) => {
        setSaving((s) => [...s, kind.id])
        const subject = { kind: 'addon' as const, id: kind.id }
        try {
            if (availability !== 'off' && !kind.on) await setInstallKind(kind.id, true)
            const policy = await getPolicy(subject)
            // Off keeps the settings, and lifts what would have forced it on agents.
            if (availability !== 'off' || kind.availability !== 'available') await setPolicy(subject, withAvailability(policy, availability === 'off' ? 'available' : availability))
            if (availability === 'off') await setInstallKind(kind.id, false)
        } catch (e) {
            toast.error(`${kind.name} was not changed`, e instanceof Error ? e.message : undefined)
        } finally {
            await load()
            setSaving((s) => s.filter((id) => id !== kind.id))
        }
    }

    return { give, kinds, failed, reload: load, save, isSaving: (id: string) => saving.includes(id) }
}

/** What to ask before an addon is given another way; only taking it away asks. */
export const giveQuestion = (kind: InstallKind, availability: Availability) =>
    availability !== 'off' ? null : kind.availability === 'required' ? liftQuestion(kind) : turnOffQuestion(kind)

/** What to ask before this switch moves; turning on never asks. */
export const questionFor = (kind: InstallKind, on: boolean) => (on ? null : kind.id === 'mcp' ? onlyGlobalQuestion(kind) : turnOffQuestion(kind))
