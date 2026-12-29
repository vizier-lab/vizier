import { useEffect, useState } from 'react'
import { allProviders, providerModels, type ModelSummary, type ProviderSummary } from '../api/endpoints/catalogue'
import { allModels } from '../api/endpoints/providers'
import { assetSrc } from './fileUrls'

type Listener = () => void

let providers: Promise<ProviderSummary[]> | undefined
let loaded: ProviderSummary[] | undefined
const models = new Map<string, Promise<ModelSummary[]>>()
const listeners = new Set<Listener>()

/** Every provider the catalogue lists, with its connection state. Loaded once; `invalidate` loads it again. */
export function loadProviders(): Promise<ProviderSummary[]> {
    providers ??= allProviders().then(
        (all) => {
            loaded = all ?? []
            listeners.forEach((l) => l())
            return loaded
        },
        (e) => {
            providers = undefined
            return Promise.reject(e)
        }
    )
    return providers
}

/** One provider's models: the listed ones, or with `all` the deprecated and no-tool-call ones too. */
export function loadModels(id: string, all = false, capability?: 'chat' | 'image', forAgent?: string): Promise<ModelSummary[]> {
    const key = `${id}${all ? ':all' : ''}${capability ? `:${capability}` : ''}${forAgent ? `:${forAgent}` : ''}`
    let hit = models.get(key)
    if (!hit) {
        hit = (all ? allModels(id) : providerModels(id, capability, forAgent)).then((m) => m ?? []).catch((e) => (models.delete(key), Promise.reject(e)))
        models.set(key, hit)
    }
    return hit
}

/** After a provider is connected, changed or removed: the next read asks the server again. */
export function invalidateCatalogue() {
    providers = undefined
    models.clear()
}

/** The provider list, once it has loaded; `reload` drops the cache and asks again. */
export function useCatalogueProviders(forAgent?: string) {
    const [list, setList] = useState<ProviderSummary[] | undefined>(loaded)
    const [failed, setFailed] = useState(false)
    useEffect(() => {
        let live = true
        const sync = () => live && loaded && setList(loaded)
        if (!forAgent) listeners.add(sync)
        const read = () => (forAgent ? allProviders(forAgent) : loadProviders())
        read().then(
            (p) => live && setList(p ?? []),
            () => live && setFailed(true)
        )
        return () => {
            live = false
            if (!forAgent) listeners.delete(sync)
        }
    }, [forAgent])
    return {
        providers: list,
        failed,
        reload: async () => {
            if (forAgent) {
                setList(await allProviders(forAgent))
                return
            }
            invalidateCatalogue()
            setList(await loadProviders())
        },
    }
}

/** The letter tile a collection carries, from its name. */
export function collectionMark(name: string): string {
    const word = name.trim()
    return (word[0] ?? '?').toUpperCase()
}

/** The props ProviderLogo / ProviderTile / ProviderRow take for a catalogue entry's logo. */
export const logoOf = (p?: { logo?: string | null; logo_full_color?: boolean; origin?: string; name?: string }) => ({
    src: assetSrc(p?.logo),
    fullColor: p?.logo_full_color,
    mark: p?.origin === 'collection' ? collectionMark(p.name ?? '') : undefined,
})

/** What the catalogue says about one model: null when it isn't listed, undefined while it loads. */
export function useModelInfo(provider?: string, model?: string): ModelSummary | null | undefined {
    const [info, setInfo] = useState<{ key: string; model: ModelSummary | null }>()
    const key = `${provider}/${model}`
    useEffect(() => {
        if (!provider || !model) return
        let live = true
        const find = async () => {
            const listed = (await loadModels(provider)).find((m) => m.id === model)
            // The plain list leaves out deprecated models, which an agent may still run on.
            return listed ?? (await loadModels(provider, true)).find((m) => m.id === model) ?? null
        }
        find()
            .catch(() => null)
            .then((found) => live && setInfo({ key, model: found }))
        return () => {
            live = false
        }
    }, [provider, model, key])
    return info?.key === key ? info.model : undefined
}
