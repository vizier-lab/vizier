// The browser transport: fetch and a WebSocket per topic, with a bearer token.
import {
    API_BASE,
    ApiError,
    aborted,
    getToken,
    relativeToApi,
    settle,
    type Envelope,
    type InboxHandle,
    type InboxOptions,
    type SaveResult,
    type Transport,
    type TopicHandle,
    type TopicOptions,
    type UploadInit,
} from './common'
import { TopicSocket } from './websocket'

async function send<T>(method: string, path: string, body: unknown, init?: { signal?: AbortSignal; raw?: boolean }): Promise<T> {
    const headers: Record<string, string> = {}
    const token = getToken()
    if (token) headers.Authorization = `Bearer ${token}`
    const isForm = typeof FormData !== 'undefined' && body instanceof FormData
    if (body !== undefined && !isForm) headers['Content-Type'] = 'application/json'
    const res = await fetch(`${API_BASE}${path}`, {
        method,
        headers,
        body: body === undefined ? undefined : isForm ? (body as FormData) : JSON.stringify(body),
        signal: init?.signal,
    })
    let json: Envelope<T> | undefined
    try {
        json = (await res.json()) as Envelope<T>
    } catch {
        json = undefined
    }
    if (!res.ok && json?.message == null && res.statusText) json = { ...(json ?? { status: res.status }), message: res.statusText }
    return settle<T>(res.status, json, path, init?.raw)
}

/** `fetch` can't say how much of a body has been sent; this can. */
function sendForm<T>(path: string, form: FormData, { onProgress, signal }: UploadInit = {}): Promise<T> {
    return new Promise<T>((resolve, reject) => {
        if (signal?.aborted) return reject(aborted())
        const xhr = new XMLHttpRequest()
        const cancel = () => xhr.abort()
        const done = (settled: () => void) => {
            signal?.removeEventListener('abort', cancel)
            settled()
        }
        xhr.open('POST', `${API_BASE}${path}`)
        const token = getToken()
        if (token) xhr.setRequestHeader('Authorization', `Bearer ${token}`)
        if (onProgress) xhr.upload.onprogress = (e) => onProgress({ sent: e.loaded, total: e.total })
        xhr.onload = () =>
            done(() => {
                let json: Envelope<T> | undefined
                try {
                    json = JSON.parse(xhr.responseText) as Envelope<T>
                } catch {
                    json = undefined
                }
                if (xhr.status >= 400 && json?.message == null && xhr.statusText) json = { ...(json ?? { status: xhr.status }), message: xhr.statusText }
                try {
                    resolve(settle<T>(xhr.status, json, path))
                } catch (e) {
                    reject(e)
                }
            })
        xhr.onerror = () => done(() => reject(new ApiError(0, 'unreachable', 'The connection to the server was lost.')))
        xhr.onabort = () => done(() => reject(aborted()))
        signal?.addEventListener('abort', cancel)
        xhr.send(form)
    })
}

export function topicUrl(t: { agentId: string; channelId: string; topicId: string }, token: string): string {
    const proto = location.protocol === 'https:' ? 'wss:' : 'ws:'
    return `${proto}//${location.host}${API_BASE}/agents/${t.agentId}/channel/${encodeURIComponent(t.channelId)}/topic/${encodeURIComponent(t.topicId)}/chat?token=${encodeURIComponent(token)}`
}

export function inboxUrl(token: string, category: string): string {
    const proto = location.protocol === 'https:' ? 'wss:' : 'ws:'
    return `${proto}//${location.host}${API_BASE}/inbox/stream?category=${encodeURIComponent(category)}&token=${encodeURIComponent(token)}`
}

export const http: Transport = {
    authMode: 'http',
    get origin() {
        return typeof location === 'undefined' ? '' : location.origin
    },
    request: (method, path, body, init) => send(method, path, body, init),
    upload: sendForm,
    fetchFile(path, init) {
        const headers: Record<string, string> = {}
        const token = getToken()
        if (token) headers.Authorization = `Bearer ${token}`
        if (init?.range) headers.Range = `bytes=${init.range[0]}-${init.range[1]}`
        return fetch(`${API_BASE}${path}`, { headers, signal: init?.signal })
    },
    assetUrl(path) {
        path = relativeToApi(path)
        const token = getToken()
        const sep = path.includes('?') ? '&' : '?'
        return `${API_BASE}${path}${token ? `${sep}token=${encodeURIComponent(token)}` : ''}`
    },
    frameUrl: (path) => `${API_BASE}${relativeToApi(path)}`,
    appFrameUrl: (path) => `${API_BASE}${relativeToApi(path)}`,
    async saveFile(path, filename, body, signal) {
        const token = getToken()
        let file: Blob
        try {
            const res =
                body === undefined
                    ? await this.fetchFile(path, { signal })
                    : await fetch(`${API_BASE}${path}`, {
                          method: 'POST',
                          headers: { 'Content-Type': 'application/json', ...(token ? { Authorization: `Bearer ${token}` } : {}) },
                          body: JSON.stringify(body),
                          signal,
                      })
            // An error's body is not the file: saved under the file's name, it would look like a download.
            if (!res.ok) settle(res.status, await res.json().catch(() => undefined), path)
            file = await res.blob()
        } catch (e) {
            if (signal?.aborted) return { status: 'cancelled' }
            throw e
        }
        if (signal?.aborted) return { status: 'cancelled' }
        const href = URL.createObjectURL(file)
        const a = document.createElement('a')
        a.href = href
        a.download = filename
        a.click()
        URL.revokeObjectURL(href)
        return { status: 'saved' }
    },
    async saveText(text, filename) {
        const href = URL.createObjectURL(new Blob([text], { type: 'application/json' }))
        const a = document.createElement('a')
        a.href = href
        a.download = filename
        a.click()
        URL.revokeObjectURL(href)
    },
    async openFile(path) {
        window.open(this.assetUrl(path), '_blank', 'noopener')
    },
    openTopic(t, opts: TopicOptions): TopicHandle {
        return new TopicSocket({
            ...opts,
            url: () => {
                const token = getToken()
                return token ? topicUrl(t, token) : null
            },
        })
    },
    openInbox(opts: InboxOptions): InboxHandle {
        return new TopicSocket({
            ...opts,
            url: () => {
                const token = getToken()
                return token ? inboxUrl(token, opts.category) : null
            },
        })
    },
    async notify() {},
}
