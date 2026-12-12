import { AddedAddonList, AddonCatalogue, type CatalogueEntry } from '@vizier/design'
import { useState } from 'react'
import type { Kind } from '../../../api/endpoints/integrations'
import { mayOfferAddon } from '../../../lib/access'
import type { AgentDraft } from '../../../lib/agentDraft'
import { AddonDialog } from '../../integrations/AddonForm'
import { AddonWarning } from '../../integrations/AddonWarning'

type Props = {
    draft: AgentDraft
    onDraft: (d: AgentDraft) => void
    kinds?: Kind[]
    permissions: string[]
    errors: Record<string, string>
}

/**
 * Custom's addons: only the chosen ones are listed, and the whole catalogue opens from "Add addon".
 * An addon with settings, or a warning, opens the same form as on its Addons page.
 */
export function AddonsSection({ draft, onDraft, kinds, permissions, errors }: Props) {
    const [browsing, setBrowsing] = useState(false)
    // The addon whose settings are open, and whether it came from the catalogue (to go back to it).
    const [setting, setSetting] = useState<{ kind: Kind; fromCatalogue: boolean }>()
    const [warning, setWarning] = useState<Kind | null>(null)

    if (!kinds) return <p className="type-small text-faint">Loading the addons…</p>
    const offered = kinds.filter((k) => mayOfferAddon(k, permissions))
    if (offered.length === 0) return <p className="type-small text-faint">Your role can’t add addons.</p>

    const kindOf = (id: string) => kinds.find((k) => k.id === id)
    const chosen = (id: string) => draft.addons.find((a) => a.kind === id)
    const put = (k: Kind, settings: Record<string, unknown>) =>
        onDraft({
            ...draft,
            addons: chosen(k.id)
                ? draft.addons.map((a) => (a.kind === k.id ? { ...a, settings } : a))
                : [...draft.addons, { kind: k.id, name: k.name, settings }],
        })
    const remove = (id: string) => onDraft({ ...draft, addons: draft.addons.filter((a) => a.kind !== id) })
    const needsForm = (k: Kind) => k.fields.length > 0

    const catalogue: CatalogueEntry[] = offered.map((k) => ({
        kind: k.id,
        name: k.name,
        description: k.description,
        state: chosen(k.id) ? 'added' : needsForm(k) || k.warning ? 'setup' : 'add',
    }))

    const pick = (id: string) => {
        const k = kindOf(id)
        if (!k) return
        if (k.warning) {
            setBrowsing(false)
            setWarning(k)
        } else if (needsForm(k)) {
            setBrowsing(false)
            setSetting({ kind: k, fromCatalogue: true })
        } else put(k, {})
    }

    const closeSettings = () => {
        if (setting?.fromCatalogue) setBrowsing(true)
        setSetting(undefined)
    }

    const problems = Object.entries(errors).filter(([key]) => key.startsWith('addon:'))

    return (
        <>
            <AddedAddonList
                addons={draft.addons.map((a) => ({ kind: a.kind, name: kindOf(a.kind)?.name ?? a.name, description: kindOf(a.kind)?.description ?? '' }))}
                onOpen={(id) => {
                    const k = kindOf(id)
                    if (k) setSetting({ kind: k, fromCatalogue: false })
                }}
                onRemove={remove}
                onAdd={() => setBrowsing(true)}
            />
            {problems.map(([key, message]) => (
                <p key={key} role="alert" className="type-small text-failed-text">
                    {message}
                </p>
            ))}

            <AddonCatalogue open={browsing} onClose={() => setBrowsing(false)} addons={catalogue} onPick={pick} />

            <AddonWarning
                kind={warning}
                agentName={draft.form.name || 'this agent'}
                onAdd={(k) => {
                    setWarning(null)
                    if (needsForm(k)) setSetting({ kind: k, fromCatalogue: true })
                    else {
                        put(k, {})
                        setBrowsing(true)
                    }
                }}
                onClose={() => {
                    setWarning(null)
                    setBrowsing(true)
                }}
            />

            <AddonDialog
                kind={setting?.kind ?? null}
                mode="install"
                initial={setting ? chosen(setting.kind.id)?.settings : undefined}
                onClose={closeSettings}
                onSave={async (k, settings) => {
                    put(k, settings)
                    closeSettings()
                }}
            />
        </>
    )
}
