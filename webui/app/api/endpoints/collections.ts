import { api } from '../client'

export type CollectionKind = 'chat' | 'image'

export type RealModel = { provider: string; model: string }

export type CollectionRule = {
    when: 'topic' | 'images' | 'long_chat' | 'references'
    topic?: string | null
    use: RealModel
}

export type CollectionModel = {
    id: string
    name: string
    kind: CollectionKind
    steps: RealModel[]
    rules: CollectionRule[]
    reader?: RealModel | null
}

export type Collection = {
    id: string
    name: string
    models: CollectionModel[]
    /** How many agents use it. */
    agents: number
    /** How many providers it draws on. */
    providers: number
}

export type CollectionDetail = Collection & {
    used_by: { id: string; name: string; work: string[]; models: { id: string; name: string }[] }[]
    roles: { role_id: string; name: string }[]
    unavailable: RealModel[]
}

export type CollectionBody = { name: string; models: CollectionModel[] }

export const listCollections = () => api.get<Collection[]>('/collections')
export const getCollection = (id: string) =>
    api.get<CollectionDetail>(`/collections/${encodeURIComponent(id)}`)
export const createCollection = (body: CollectionBody) => api.post<CollectionDetail>('/collections', body)
export const updateCollection = (id: string, body: CollectionBody, confirm = false) =>
    api.put<CollectionDetail>(
        `/collections/${encodeURIComponent(id)}${confirm ? '?confirm=true' : ''}`,
        body
    )
export const deleteCollection = (id: string, confirm = false) =>
    api.delete<void>(`/collections/${encodeURIComponent(id)}${confirm ? '?confirm=true' : ''}`)
