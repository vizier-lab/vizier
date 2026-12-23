import { HighlightMatch, Icon, ProviderLogo, type PickerProps, type PickerSection } from '@vizier/design'
import { useEffect, useMemo, useState } from 'react'
import { type ModelSummary, type ProviderSummary } from '../../api/endpoints/catalogue'
import { loadModels, loadProviders, logoOf } from '../../lib/catalogue'
import { useSession } from '../../stores/session'
import type { ModelOverride } from '../../api/frames'

const MEDIA_ONLY = new Set(['elevenlabs', 'voyageai', 'hyperbolic'])
export type ModelChoice = { provider: string; model: string; name: string; providerInfo?: ProviderSummary; modelInfo?: ModelSummary; isDefault?: boolean; unavailable?: boolean }

type AgentModel = { provider: string; model: string } | null | undefined

export const modelLabel = (choice: Pick<ModelChoice, 'provider' | 'model'>) => `${choice.provider}/${choice.model}`

/** The models a conversation can be switched to, and what its saved choice means now. */
export function useModelChoices(value: ModelOverride | null, defaultModel: AgentModel) {
    const [query, setQuery] = useState('')
    const [providers, setProviders] = useState<ProviderSummary[]>()
    const [choices, setChoices] = useState<ModelChoice[]>([])
    const [loading, setLoading] = useState(true)
    const [failed, setFailed] = useState(false)
    const userId = useSession((state) => state.user?.user_id)

    useEffect(() => {
        let live = true
        setLoading(true)
        void loadProviders().then(async (all) => {
            const eligible = all.filter((provider) =>
                provider.dialect != null && provider.kind !== 'media' && !MEDIA_ONLY.has(provider.id) &&
                (provider.connection.status === 'connected' || provider.kind === 'local') &&
                (provider.id !== 'dummyplug' || provider.origin === 'builtin') &&
                (provider.id !== 'dummyplug' || !!userId)
            )
            const lists = await Promise.all(eligible.map(async (provider) => ({
                provider,
                models: await loadModels(provider.id).catch(() => null),
            })))
            if (!live) return
            setProviders(eligible)
            if (lists.some((row) => row.models === null)) throw new Error('model catalogue request failed')
            setChoices(lists.flatMap(({ provider, models }) => (models ?? []).map((model) => ({
                provider: provider.id,
                model: model.id,
                name: model.name,
                providerInfo: provider,
                modelInfo: model,
            }))))
            setFailed(false)
        }).catch(() => {
            if (live) setFailed(true)
        }).finally(() => {
            if (live) setLoading(false)
        })
        return () => { live = false }
    }, [userId])

    const loaded = !loading && !failed
    const saved = value && choices.find((choice) => choice.provider === value.provider && choice.model === value.model)
    const stale: ModelChoice | null = value && loaded && !saved
        ? { provider: value.provider, model: value.model, name: modelLabel(value), unavailable: true }
        : null
    const options = useMemo(() => {
        const q = query.trim().toLowerCase()
        const matching = choices.filter((choice) => !q || modelLabel(choice).toLowerCase().includes(q) || choice.name.toLowerCase().includes(q))
        return [{ provider: '', model: '', name: 'Agent default', isDefault: true }, ...matching]
    }, [choices, query])
    const sections: PickerSection<ModelChoice>[] = [{ items: options }]
    // A saved choice missing from the list stays on the trigger, but as a refused row it is not
    // offered again as if it could be picked.
    const selectedProvider = providers?.find((provider) => provider.id === value?.provider)
    const shownProvider = value ? selectedProvider : providers?.find((provider) => provider.id === defaultModel?.provider)
    const available = value === null || !loaded || (!!saved && !failed)
    return { value, defaultModel, query, setQuery, choices, sections, loading, failed, loaded, saved, stale, shownProvider, available }
}

/** The list of models as a Picker shows it, for a picker that opens from a button and for one in place. */
export function modelList(
    { value, defaultModel, query, setQuery, choices, sections, loading, failed }: ReturnType<typeof useModelChoices>,
    onChange: (choice: ModelOverride | null) => void
): Pick<PickerProps<ModelChoice>, 'label' | 'itemHeight' | 'search' | 'sections' | 'getKey' | 'loading' | 'empty' | 'onSelect' | 'renderItem'> {
    return {
        label: 'Chat model',
        itemHeight: 48,
        search: { placeholder: 'Search provider and model', value: query, onChange: setQuery, total: loading ? undefined : `${choices.length}` },
        sections,
        getKey: (choice) => (choice.isDefault ? 'agent-default' : modelLabel(choice)),
        loading,
        empty: failed ? 'The model catalogue could not be loaded.' : choices.length === 0 ? 'No eligible chat models are available.' : 'No matching models.',
        onSelect: (choice) => {
            if (choice.unavailable) return
            setQuery('')
            onChange(choice.isDefault ? null : { provider: choice.provider, model: choice.model })
        },
        renderItem: (choice, { query, active }) => <ModelChoiceRow choice={choice} query={query} active={active} current={choice.isDefault ? !value : modelLabel(choice) === (value && modelLabel(value))} own={defaultModel ? modelLabel(defaultModel) : undefined} />,
    }
}

/** `own` is the agent's own model, which Agent default stands for. */
function ModelChoiceRow({ choice, query, active, current, own }: { choice: ModelChoice; query: string; active: boolean; current: boolean; own?: string }) {
    return choice.isDefault ? (
        <div className="flex min-w-0 flex-1 items-center gap-10">
            <div className="flex min-w-0 flex-1 flex-col">
                <span className="type-ui text-fg">Agent default</span>
                {own && <span className="truncate type-small text-faint">{own}</span>}
            </div>
            {current && <Icon name="check" size={14} className="shrink-0" />}
        </div>
    ) : (
        <div className={`flex min-w-0 flex-1 items-center gap-10 ${choice.unavailable && !active ? 'opacity-50' : ''}`}>
            <ProviderLogo provider={choice.provider} name={choice.providerInfo?.name ?? choice.provider} size="sm" {...logoOf(choice.providerInfo)} />
            <div className="flex min-w-0 flex-1 flex-col">
                <span className="truncate type-ui text-fg"><HighlightMatch text={modelLabel(choice)} query={query} /></span>
                <span className="truncate type-small text-faint">{choice.name}</span>
            </div>
            {choice.unavailable && <span className="shrink-0 type-small text-retrying">unavailable</span>}
            {current && <Icon name="check" size={14} className="shrink-0" />}
        </div>
    )
}
