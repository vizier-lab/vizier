// What an app's owner changes or loses from its menu (spec 072 frames Q and R).

import { iconNames, type IconName } from '@vizier/design'
import type { AppDetail, AppUpdate } from '../../api/endpoints/apps'

/** What stands for an app. `picture` is a `data:` URL, shown instead of the icon. */
export type Look = { icon: string | null; picture: string | null }

/** The icon a name draws, or none: an unknown name shows the app's first letter. */
export const drawn = (name: string | null | undefined): IconName | null =>
    name && iconNames.includes(name as IconName) ? (name as IconName) : null

export const lookOf = (app: { icon?: string | null; picture?: string | null }): Look => ({ icon: drawn(app.icon), picture: app.picture ?? null })

/** The bytes of a `data:` URL, as the app's routes take them. */
export const base64Of = (url: string) => url.slice(url.indexOf(',') + 1)

/** What saving the dialog changes; null when nothing does. An empty icon takes the icon or picture away. */
export function renamePatch(app: { name: string; icon?: string | null; picture?: string | null }, name: string, look: Look): AppUpdate | null {
    const patch: AppUpdate = {}
    const before = lookOf(app)
    if (name.trim() !== app.name) patch.name = name.trim()
    if (look.picture) {
        if (look.picture !== before.picture) patch.picture = base64Of(look.picture)
    } else if (before.picture || drawn(look.icon) !== before.icon) patch.icon = drawn(look.icon) ?? ''
    return Object.keys(patch).length ? patch : null
}

/** What removing the app loses. */
export function removalMessage(app: Pick<AppDetail, 'latest_version'>): string {
    const versions = app.latest_version === 1 ? 'version' : `${app.latest_version} versions`
    const lost =
        app.latest_version === 0
            ? 'This deletes the draft and can’t be undone.'
            : `This deletes its ${versions}, data and files, and can’t be undone.`
    return `${lost} Its conversations stay with their agents.`
}
