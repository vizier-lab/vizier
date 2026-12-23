import { appChannel } from '../../api/endpoints/apps'
import { sideChannel } from '../../api/endpoints/chat'
import type { SearchTarget } from '../../api/endpoints/search'
import { bundleHref, docHref } from '../../lib/memoryTree'
import { PAGE_PATH } from '../shell/pages'

/** An app as far as opening its conversation needs it: which agent drives it now. */
export type DrivenApp = { id: string; driver?: { agent_id: string } | null }

const enc = encodeURIComponent

/**
 * The path a server result opens at. `apps` are the person's, so an app's conversation opens
 * beside its app while this agent still drives it, and in the agent's chat otherwise.
 */
export function targetHref({ route, params }: SearchTarget, apps: DrivenApp[] = []): string | undefined {
    const { agent } = params
    if (!agent) return undefined
    const base = `/${enc(agent)}`
    switch (route) {
        case 'chat':
            return chatHref(base, params, apps)
        case 'memory':
            if (!params.bundle) return `${base}/memory`
            return params.path ? docHref(enc(agent), params.bundle, params.path) : bundleHref(enc(agent), params.bundle)
        case 'artifacts':
            return params.artifact ? `${base}/artifacts?artifact=${enc(params.artifact)}` : `${base}/artifacts`
        case 'skills':
            return params.skill ? `${base}/skills/${enc(params.skill)}` : `${base}/skills`
        case 'functions':
            return params.function ? `${base}/functions/${enc(params.function)}` : `${base}/functions`
        case 'schedules':
            return params.task ? `${base}/tasks/${enc(params.task)}` : `${base}/tasks`
        case 'triggers':
            return params.trigger ? `${base}/triggers/${enc(params.trigger)}` : `${base}/triggers`
        case 'connections': {
            const tab = params.family === 'addon' ? 'addons' : params.family === 'mcp' ? 'mcp' : 'channels'
            return base + PAGE_PATH[tab]
        }
        default:
            return undefined
    }
}

/** `channel` is the conversation's slug: `http__<user>__…`, `discord__…`, `app__<user>__<app>`. */
function chatHref(base: string, params: Record<string, string>, apps: DrivenApp[]): string {
    const { channel = '', topic = '', at } = params
    const mark = at ? `at=${enc(at)}` : ''
    const query = (first: string) => [first, mark].filter(Boolean).join('&')
    const withQuery = (path: string, first = '') => (query(first) ? `${path}?${query(first)}` : path)

    const tail = channel.slice(channel.lastIndexOf('__') + 2)
    const side = channel.startsWith('http__') && tail.startsWith(sideChannel(''))
    if (channel.startsWith('http__') && !side) return withQuery(`${base}/chat/${enc(topic)}`)
    if (side || channel.startsWith('app__')) {
        const appId = side ? tail.slice(sideChannel('').length) : tail
        const app = apps.find((a) => a.id === appId)
        if (app?.driver?.agent_id === params.agent) return withQuery(`/apps/${enc(appId)}/${enc(topic)}`)
        return withQuery(`${base}/chat/${enc(topic)}`, `channel=${side ? sideChannel(enc(appId)) : appChannel(enc(appId))}`)
    }
    return withQuery(`${base}/chat/read`, `channel=${enc(channel)}`)
}
