// The rail's arrangement, as pure functions. A section is a list of entries: a tile (an agent or
// an app, by id) or a folder of tiles of the same kind. A key is how the rail names one thing:
// `agent:<id>`, `app:<id>` or `folder:<id>`. A tile's kind is the section it lives in, so only its
// id is stored.
//
// Every operation returns the same array when it changes nothing, so a caller can tell a no-op.

export type TileEntry = { type: 'tile'; id: string }
export type FolderEntry = { type: 'folder'; id: string; tiles: string[] }
export type Entry = TileEntry | FolderEntry
export type Arrangement = { agents: Entry[]; apps: Entry[] }
export type Section = 'agents' | 'apps'

const FOLDER = 'folder:'
const isFolderKey = (key: string) => key.startsWith(FOLDER)
const idOf = (key: string) => key.slice(key.indexOf(':') + 1)

export const tile = (id: string): TileEntry => ({ type: 'tile', id })

/** The key the rail gives an entry of `section`. */
export const keyOf = (section: Section, entry: Entry) =>
    entry.type === 'folder' ? `${FOLDER}${entry.id}` : `${section === 'agents' ? 'agent' : 'app'}:${entry.id}`

/** The key of a tile of `section`, by id. */
export const tileKey = (section: Section, id: string) => keyOf(section, tile(id))

/** Every tile id of a section, in order, folders opened out. */
export const tilesOf = (entries: readonly Entry[]): string[] =>
    entries.flatMap((e) => (e.type === 'folder' ? e.tiles : [e.id]))

/**
 * What the rail shows: the stored entries against the tiles the person can see now.
 * - a stored tile that is not visible is left out, and a folder left empty with it;
 * - a visible tile the entries do not name goes to the end, outside every folder;
 * - with nothing stored it is the visible tiles in the order given.
 */
export function arrange(stored: readonly Entry[] | undefined, visible: readonly string[]): Entry[] {
    const seeable = new Set(visible)
    const seen = new Set<string>()
    const out: Entry[] = []
    const take = (id: string) => seeable.has(id) && !seen.has(id) && (seen.add(id), true)
    for (const entry of stored ?? []) {
        if (entry.type === 'tile') {
            if (take(entry.id)) out.push(entry)
        } else {
            const tiles = entry.tiles.filter(take)
            if (tiles.length) out.push({ type: 'folder', id: entry.id, tiles })
        }
    }
    for (const id of visible) if (take(id)) out.push(tile(id))
    return out
}

type Where = { top: number } | { folder: number; index: number }

function find(entries: readonly Entry[], key: string): Where | null {
    if (isFolderKey(key)) {
        const top = entries.findIndex((e) => e.type === 'folder' && e.id === idOf(key))
        return top < 0 ? null : { top }
    }
    const id = idOf(key)
    for (let i = 0; i < entries.length; i++) {
        const e = entries[i]
        if (e.type === 'tile') {
            if (e.id === id) return { top: i }
        } else {
            const index = e.tiles.indexOf(id)
            if (index >= 0) return { folder: i, index }
        }
    }
    return null
}

/** The entries without what `at` points to, and what it was. A folder emptied by it goes too. */
function take(entries: readonly Entry[], at: Where): { rest: Entry[]; item: Entry } {
    const rest = [...entries]
    if ('top' in at) return { rest, item: rest.splice(at.top, 1)[0] }
    const folder = rest[at.folder] as FolderEntry
    const tiles = folder.tiles.filter((_, i) => i !== at.index)
    const item = tile(folder.tiles[at.index])
    if (tiles.length) rest[at.folder] = { ...folder, tiles }
    else rest.splice(at.folder, 1)
    return { rest, item }
}

const same = (a: readonly Entry[], b: readonly Entry[]) => JSON.stringify(a) === JSON.stringify(b)

/** Keep the old array when nothing changed, so a drop that does nothing saves nothing. */
const changed = (before: readonly Entry[], after: Entry[]) => (same(before, after) ? (before as Entry[]) : after)

/** Move a tile or a folder before or after another thing of the same section. */
export function reorder(entries: Entry[], key: string, target: string, place: 'before' | 'after'): Entry[] {
    if (key === target) return entries
    const from = find(entries, key)
    const to0 = find(entries, target)
    if (!from || !to0) return entries
    // A folder holds no folder.
    if (isFolderKey(key) && 'folder' in to0) return entries
    const { rest, item } = take(entries, from)
    const to = find(rest, target)
    if (!to) return entries
    if ('top' in to) {
        rest.splice(to.top + (place === 'after' ? 1 : 0), 0, item)
    } else {
        const folder = rest[to.folder] as FolderEntry
        const tiles = [...folder.tiles]
        tiles.splice(to.index + (place === 'after' ? 1 : 0), 0, (item as TileEntry).id)
        rest[to.folder] = { ...folder, tiles }
    }
    return changed(entries, rest)
}

/** Move a tile or folder one place within the list it is in (the section, or its folder). */
export function step(entries: Entry[], key: string, by: -1 | 1): Entry[] {
    const at = find(entries, key)
    if (!at) return entries
    const swap = <T>(list: readonly T[], i: number): T[] | null => {
        const j = i + by
        if (j < 0 || j >= list.length) return null
        const next = [...list]
        ;[next[i], next[j]] = [next[j], next[i]]
        return next
    }
    if ('top' in at) return swap(entries, at.top) ?? entries
    const folder = entries[at.folder] as FolderEntry
    const tiles = swap(folder.tiles, at.index)
    if (!tiles) return entries
    const next = [...entries]
    next[at.folder] = { ...folder, tiles }
    return next
}

/** Drop a tile on another tile: a new folder takes the target's place, holding it then the tile. */
export function group(entries: Entry[], key: string, target: string, folderId: string): Entry[] {
    if (isFolderKey(key) || isFolderKey(target) || key === target) return entries
    const from = find(entries, key)
    const onto = find(entries, target)
    // A tile already in a folder is not a place to group at.
    if (!from || !onto || !('top' in onto)) return entries
    const { rest } = take(entries, from)
    const at = find(rest, target)
    if (!at || !('top' in at)) return entries
    rest[at.top] = { type: 'folder', id: folderId, tiles: [idOf(target), idOf(key)] }
    return rest
}

/** Drop a tile on a folder: it joins at the end, leaving any folder it was in. */
export function add(entries: Entry[], key: string, folder: string): Entry[] {
    if (isFolderKey(key) || !isFolderKey(folder)) return entries
    const from = find(entries, key)
    const into = find(entries, folder)
    if (!from || !into || !('top' in into)) return entries
    if ('folder' in from && from.folder === into.top) return entries
    const { rest } = take(entries, from)
    const at = find(rest, folder)
    if (!at || !('top' in at)) return entries
    const f = rest[at.top] as FolderEntry
    rest[at.top] = { ...f, tiles: [...f.tiles, idOf(key)] }
    return rest
}

/** Take a tile out of its folder, into the section just after it. */
export function leave(entries: Entry[], key: string): Entry[] {
    const at = find(entries, key)
    if (!at || !('folder' in at)) return entries
    const folder = entries[at.folder] as FolderEntry
    const next = [...entries]
    const out = tile(idOf(key))
    if (folder.tiles.length === 1) next[at.folder] = out
    else {
        next[at.folder] = { ...folder, tiles: folder.tiles.filter((_, i) => i !== at.index) }
        next.splice(at.folder + 1, 0, out)
    }
    return next
}

/** Dissolve a folder: its tiles take its place, in order. */
export function ungroup(entries: Entry[], folder: string): Entry[] {
    const at = find(entries, folder)
    if (!at || !('top' in at)) return entries
    const f = entries[at.top] as FolderEntry
    const next = [...entries]
    next.splice(at.top, 1, ...f.tiles.map(tile))
    return next
}

/** A tile that is gone, wherever it was; a folder emptied by it goes too. */
export function remove(entries: Entry[], id: string): Entry[] {
    const at = find(entries, `x:${id}`)
    return at ? take(entries, at).rest : entries
}

/** Apply a gesture of the rail to a section. `proposed` is a tile that has no place yet. */
export type Gesture =
    | { kind: 'reorder'; key: string; target: string; place: 'before' | 'after' }
    | { kind: 'group'; key: string; target: string }
    | { kind: 'add'; key: string; folder: string }
    | { kind: 'step'; key: string; by: -1 | 1 }
    | { kind: 'leave'; key: string }
    | { kind: 'ungroup'; folder: string }

export function apply(entries: Entry[], gesture: Gesture, newFolderId: () => string): Entry[] {
    switch (gesture.kind) {
        case 'reorder':
            return reorder(entries, gesture.key, gesture.target, gesture.place)
        case 'group':
            return group(entries, gesture.key, gesture.target, newFolderId())
        case 'add':
            return add(entries, gesture.key, gesture.folder)
        case 'step':
            return step(entries, gesture.key, gesture.by)
        case 'leave':
            return leave(entries, gesture.key)
        case 'ungroup':
            return ungroup(entries, gesture.folder)
    }
}

/**
 * The browser-only order this app kept before the arrangement was saved: agents by their id, apps
 * as `app:<id>`, in one array. Temporary, for #82.
 */
export function adoptOldOrder(stored: readonly string[]): Arrangement {
    const agents: Entry[] = []
    const apps: Entry[] = []
    for (const key of stored) {
        if (key.startsWith('app:')) {
            if (key !== 'app:proposed') apps.push(tile(key.slice(4)))
        } else {
            agents.push(tile(key.replace(/^agent:/, '')))
        }
    }
    return { agents, apps }
}
