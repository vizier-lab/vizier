// What an app's owner changes or loses from its menu (spec 071 frames Q and R).

import { iconNames, type IconName } from '@vizier/design'
import type { AppDetail, AppUpdate } from '../../api/endpoints/apps'

/** The icons the rename dialog offers; with the "no icon" cell they make two rows of nine. */
const OFFERED: IconName[] = [
    'square-check', 'list-checks', 'list', 'calendar', 'book', 'file', 'folder', 'wallet', 'clock',
    'activity', 'newspaper', 'plane', 'lightbulb', 'shopping-cart', 'music', 'calculator', 'chart-column',
]

/** The icon a name draws, or none: an unknown name shows the app's first letter. */
const drawn = (name: string | null | undefined): IconName | null =>
    name && iconNames.includes(name as IconName) ? (name as IconName) : null

/** The cells of the picker, always including the icon the app has now. */
export function iconChoices(current: string | null | undefined): { icons: IconName[]; value: IconName | null } {
    const value = drawn(current)
    const icons = value && !OFFERED.includes(value) ? [value, ...OFFERED.slice(0, -1)] : OFFERED
    return { icons, value }
}

/** What saving the dialog changes; null when nothing does. An empty icon takes the icon away. */
export function renamePatch(
    app: { name: string; icon?: string | null },
    name: string,
    icon: IconName | null
): AppUpdate | null {
    const patch: AppUpdate = {}
    if (name.trim() !== app.name) patch.name = name.trim()
    if (icon !== drawn(app.icon)) patch.icon = icon ?? ''
    return Object.keys(patch).length ? patch : null
}

/** What removing the app loses (FR-034). */
export function removalMessage(app: Pick<AppDetail, 'latest_version'>): string {
    const versions = app.latest_version === 1 ? 'version' : `${app.latest_version} versions`
    const lost =
        app.latest_version === 0
            ? 'This deletes the draft and can’t be undone.'
            : `This deletes its ${versions}, data, files, schedules and approvals, and can’t be undone.`
    return `${lost} Its conversations stay with their agents.`
}
