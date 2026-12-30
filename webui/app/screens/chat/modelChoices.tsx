import { EffortControl, HighlightMatch, Icon, ProviderLogo, type PickerProps, type PickerSection } from '@vizier/design'
import { useCallback, useEffect, useMemo, useState } from 'react'
import { type ModelSummary, type ProviderSummary } from '../../api/endpoints/catalogue'
import { loadModels, loadProviders, logoOf } from '../../lib/catalogue'
import { effortLabel, effortLevels, fitEffort, isEffort, replacedNote, type Effort } from '../../lib/effort'
import { tidy, type ChatChoice } from '../../lib/modelOverride'
import { useSession } from '../../stores/session'

const MEDIA_ONLY = new Set(['elevenlabs', 'voyageai', 'hyperbolic'])
export type ModelChoice = { provider: string; model: string; name: string; providerInfo?: ProviderSummary; modelInfo?: ModelSummary }

/** The agent's own model and thinking effort. */
export type AgentModel = { provider: string; model: string; effort?: Effort | null } | null | undefined

export const modelLabel = (choice: Pick<ModelChoice, 'provider' | 'model'>) => `${choice.provider}/${choice.model}`

/** What a picker and its trigger show: the provider's and model's names, never their ids. */
export const modelDisplay = (choice: Pick<ModelChoice, 'provider' | 'model' | 'name' | 'providerInfo'>) =>
    `${choice.providerInfo?.name ?? choice.provider}/${choice.name || choice.model}`

/** The models a conversation can be switched to, and what its saved choice means now. */
export function useModelChoices(value: ChatChoice | null, own: AgentModel) {
    const [query, setQuery] = useState('')
    // The provider picked on the rail; until then the one in use.
    const [picked, setPicked] = useState<string>()
    const [listed, setListed] = useState<ModelChoice[]>([])
    const [loading, setLoading] = useState(true)
    const [failed, setFailed] = useState(false)
    const userId = useSession((state) => state.user?.user_id)
    const ownProvider = own?.provider
    const chosenProvider = value?.model?.provider

    useEffect(() => {
        let live = true
        setLoading(true)
        void loadProviders().then(async (all) => {
            const eligible = all.filter((provider) =>
                (provider.dialect != null || provider.origin === 'collection') && provider.kind !== 'media' && !MEDIA_ONLY.has(provider.id) &&
                // A local server needs no key, so it counts as set up only once saved or already in use.
                (provider.connection.status === 'connected' ||
                    (provider.kind === 'local' && (provider.id === ownProvider || provider.id === chosenProvider))) &&
                (provider.id !== 'dummyplug' || provider.origin === 'builtin') &&
                (provider.id !== 'dummyplug' || !!userId)
            )
            const lists = await Promise.all(eligible.map(async (provider) => ({
                provider,
                models: await loadModels(provider.id).catch(() => null),
            })))
            if (!live) return
            if (lists.some((row) => row.models === null)) throw new Error('model catalogue request failed')
            setListed(lists.flatMap(({ provider, models }) => (models ?? []).map((model) => ({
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
    }, [userId, ownProvider, chosenProvider])

    const ownModel = own?.model
    // The agent's own model is always there to go back to, even one the catalogue doesn't list.
    const choices = useMemo(() => {
        if (!ownProvider || !ownModel || listed.some((c) => c.provider === ownProvider && c.model === ownModel)) return listed
        const providerInfo = listed.find((c) => c.provider === ownProvider)?.providerInfo
        return [{ provider: ownProvider, model: ownModel, name: ownModel, providerInfo }, ...listed]
    }, [listed, ownProvider, ownModel])

    const chosen = value?.model ?? null
    const loaded = !loading && !failed
    const saved = chosen && choices.find((choice) => choice.provider === chosen.provider && choice.model === chosen.model)
    const stale = !!chosen && loaded && !saved ? modelLabel(chosen) : null
    const current = chosen ? (saved ?? undefined) : choices.find((c) => c.provider === ownProvider && c.model === ownModel)

    const providers = useMemo(() => [...new Map(choices.map((c) => [c.provider, c.providerInfo])).entries()].map(([id, info]) => ({ id, info })), [choices])
    const inUse = chosen?.provider ?? ownProvider
    const tab = picked ?? (providers.some((p) => p.id === inUse) ? inUse : providers[0]?.id)
    const currentKey = current && modelLabel(current)
    const sections: PickerSection<ModelChoice>[] = useMemo(() => {
        const q = query.trim().toLowerCase()
        const items = q
            ? choices.filter((c) => `${modelLabel(c)} ${c.name} ${c.providerInfo?.name ?? ''}`.toLowerCase().includes(q))
            : choices.filter((c) => c.provider === tab)
        // The model in use comes first, so it never has to be looked for in a long list.
        const first = items.findIndex((c) => modelLabel(c) === currentKey)
        if (first > 0) items.unshift(...items.splice(first, 1))
        return [{ items }]
    }, [choices, query, tab, currentKey])
    /** Names that more than one model of a provider has, so its id is needed to tell them apart. */
    const shared = useMemo(() => {
        const seen = new Set<string>()
        const twice = new Set<string>()
        for (const c of choices) {
            const name = `${c.provider}/${c.name}`
            if (seen.has(name)) twice.add(name)
            seen.add(name)
        }
        return twice
    }, [choices])

    const offered = current?.modelInfo?.caps.effort ?? []
    const wanted = value?.effort ?? own?.effort ?? null
    const reset = useCallback(() => {
        setQuery('')
        setPicked(undefined)
    }, [])
    const available = chosen === null || !loaded || !!saved
    return { value, own, query, setQuery, choices, sections, shared, providers, tab, setTab: setPicked, reset, loading, failed, loaded, saved, stale, current, offered, wanted, available }
}

export type ModelChoices = ReturnType<typeof useModelChoices>

/** The level in force for this conversation, by name; nothing when the model decides. */
export function levelInForce({ wanted, offered }: Pick<ModelChoices, 'wanted' | 'offered'>): string | undefined {
    const level = fitEffort(wanted, offered)
    return level && effortLabel(level)
}

type ModelList = Pick<
    PickerProps<ModelChoice>,
    'label' | 'itemHeight' | 'search' | 'rail' | 'stayOpen' | 'selectedKey' | 'sections' | 'getKey' | 'loading' | 'empty' | 'onSelect' | 'renderItem' | 'footer'
>

/** The list of models as a Picker shows it, for a picker that opens from a button and for one in place. */
export function modelList(models: ModelChoices, onChange: (choice: ChatChoice | null) => void, touch = false, across = false): ModelList {
    const { value, own, query, setQuery, choices, sections, shared, providers, tab, setTab, reset, loading, failed, current, offered, wanted } = models
    const isOwn = (c: Pick<ModelChoice, 'provider' | 'model'>) => c.provider === own?.provider && c.model === own.model
    const fitted = fitEffort(wanted, offered)
    return {
        label: 'Chat model',
        itemHeight: touch ? 44 : 36,
        search: { placeholder: loading || choices.length === 0 ? 'Search models' : `Search ${choices.length} ${choices.length === 1 ? 'model' : 'models'}`, value: query, onChange: setQuery },
        rail:
            providers.length > 1
                ? {
                      label: 'Providers',
                      across,
                      items: providers.map(({ id, info }) => ({
                          id,
                          label: info?.name ?? id,
                          icon: <ProviderLogo provider={id} name={info?.name ?? id} size="sm" {...logoOf(info)} />,
                      })),
                      value: query.trim() ? undefined : tab,
                      onChange: (id) => {
                          setQuery('')
                          setTab(id)
                      },
                  }
                : undefined,
        stayOpen: true,
        selectedKey: current && modelLabel(current),
        sections,
        getKey: modelLabel,
        loading,
        empty: failed ? 'The model catalogue could not be loaded.' : choices.length === 0 ? 'No eligible chat models are available.' : 'No matching models.',
        onSelect: (choice) => {
            reset()
            onChange(tidy({ model: isOwn(choice) ? undefined : { provider: choice.provider, model: choice.model }, effort: value?.effort }))
        },
        renderItem: (choice, { query }) => {
            const providerName = choice.providerInfo?.name ?? choice.provider
            const collection = choice.providerInfo?.origin === 'collection'
            const collectionFact = collection ? (choice.modelInfo?.routed ? 'Chosen per message' : (choice.modelInfo?.runs_on ?? '')) : ''
            return (
                <span title={modelDisplay(choice)} className="flex min-w-0 flex-1 items-center gap-10">
                    <span className="min-w-0 truncate type-ui text-fg">
                        <HighlightMatch text={choice.name} query={query} />
                    </span>
                    {shared.has(`${choice.provider}/${choice.name}`) && <span className="min-w-0 truncate type-mono-xs text-faint">{choice.model}</span>}
                    <span className="ml-auto shrink-0 type-small text-faint">
                        {[collectionFact, query.trim() && providerName, isOwn(choice) && 'Agent default'].filter(Boolean).join(' · ')}
                    </span>
                    {current && modelLabel(choice) === modelLabel(current) && <Icon name="check" size={14} className="shrink-0" />}
                </span>
            )
        },
        footer: (
            <EffortControl
                segmented={touch}
                levels={effortLevels(offered)}
                value={fitted}
                note={replacedNote(wanted, offered)}
                onChange={(effort) => isEffort(effort) && onChange(tidy({ model: value?.model, effort }))}
                onReset={
                    value
                        ? () => {
                              reset()
                              onChange(null)
                          }
                        : undefined
                }
                resetTitle="Back to the agent’s model and effort"
            />
        ),
    }
}
