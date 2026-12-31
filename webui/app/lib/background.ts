import { isScene, type SceneId } from '@vizier/design/scenes'

/** A person's own picture, as it was kept. Its bytes are in the browser's database, by `id`. */
export type OwnPicture = {
    id: string
    name: string
    type: string
    size: number
    width: number
    height: number
    /** It is an animation. */
    moving: boolean
}

/** What is behind Home and chats, on this device. */
export type Background = {
    shown: 'none' | 'picture' | SceneId
    /** Kept while something else is shown, so it can be gone back to. */
    picture: OwnPicture | null
    where: 'all' | 'home'
    /** The picture drawn in dots. */
    dots: boolean
    /** 10 to 100. */
    strength: number
    play: boolean
    /** Which part of the picture stays in view: 0 to 1 from the left and the top. */
    x: number
    y: number
}

export const NO_BACKGROUND: Background = { shown: 'none', picture: null, where: 'all', dots: false, strength: 100, play: true, x: 0.5, y: 0.5 }

export const MIN_STRENGTH = 10
export const PICTURE_TYPES = ['image/png', 'image/jpeg', 'image/webp', 'image/avif', 'image/gif']
export const PICTURE_KINDS = 'PNG, JPEG, WebP, AVIF or GIF'
export const PICTURE_LIMIT = 20 * 1024 * 1024

const within = (value: unknown, low: number, high: number, otherwise: number) =>
    typeof value === 'number' && Number.isFinite(value) ? Math.min(high, Math.max(low, value)) : otherwise

function pictureOf(raw: unknown): OwnPicture | null {
    if (!raw || typeof raw !== 'object') return null
    const p = raw as Record<string, unknown>
    const text = (key: string) => typeof p[key] === 'string' && p[key] !== ''
    const count = (key: string) => typeof p[key] === 'number' && (p[key] as number) > 0
    if (!text('id') || !text('name') || !text('type') || !count('size') || !count('width') || !count('height')) return null
    return { id: p.id, name: p.name, type: p.type, size: p.size, width: p.width, height: p.height, moving: p.moving === true } as OwnPicture
}

/** The settings as stored, trusting nothing about them. */
export function readBackground(raw: string | null): Background {
    if (!raw) return NO_BACKGROUND
    try {
        const b = JSON.parse(raw) as Record<string, unknown> | null
        if (!b || typeof b !== 'object') return NO_BACKGROUND
        const picture = pictureOf(b.picture)
        const shown = isScene(b.shown) ? b.shown : b.shown === 'picture' && picture ? 'picture' : 'none'
        return {
            shown,
            picture,
            where: b.where === 'home' ? 'home' : 'all',
            dots: b.dots === true,
            strength: within(b.strength, MIN_STRENGTH, 100, 100),
            play: b.play !== false,
            x: within(b.x, 0, 1, 0.5),
            y: within(b.y, 0, 1, 0.5),
        }
    } catch {
        return NO_BACKGROUND
    }
}

/** Why a file can't be a background, or null. */
export function pictureProblem(file: { name: string; type: string; size: number }): string | null {
    if (!PICTURE_TYPES.includes(file.type)) return `${file.name} isn’t a picture Vizier can use. Use ${PICTURE_KINDS}.`
    if (file.size > PICTURE_LIMIT) return `${file.name} is over 20 MB. Choose a smaller one.`
    return null
}

const has = (bytes: Uint8Array, word: string) => {
    const codes = [...word].map((c) => c.charCodeAt(0))
    outer: for (let i = 0; i <= bytes.length - codes.length; i++) {
        for (let j = 0; j < codes.length; j++) if (bytes[i + j] !== codes[j]) continue outer
        return true
    }
    return false
}

/** Whether a file is an animation, from its first bytes. A GIF is taken to be one. */
export function isMoving(type: string, start: Uint8Array): boolean {
    if (type === 'image/gif') return true
    if (type === 'image/webp') return has(start.subarray(0, 64), 'ANIM')
    if (type === 'image/avif') return has(start.subarray(0, 64), 'avis')
    // An animated PNG says so before its first picture data.
    if (type === 'image/png') return has(start, 'acTL')
    return false
}
