import { describe, expect, it } from 'vitest'
import { isMoving, NO_BACKGROUND, pictureProblem, PICTURE_LIMIT, readBackground } from './background'

const PICTURE = { id: 'p1', name: 'sea.jpg', type: 'image/jpeg', size: 10, width: 4, height: 3, moving: false }

describe('the stored background', () => {
    it('is none until something is chosen, and when it cannot be read', () => {
        for (const raw of [null, '', 'nope', 'null', '[]', '7', '{"shown":"volcano"}']) expect(readBackground(raw)).toEqual(NO_BACKGROUND)
    })
    it('comes back as it was saved', () => {
        const saved = { shown: 'picture' as const, picture: PICTURE, where: 'home' as const, dots: true, strength: 40, play: false, x: 0.2, y: 1 }
        expect(readBackground(JSON.stringify(saved))).toEqual(saved)
    })
    it('holds numbers within their limits', () => {
        expect(readBackground(JSON.stringify({ shown: 'tide', strength: 0, x: -3, y: 'a' }))).toMatchObject({ shown: 'tide', strength: 10, x: 0, y: 0.5 })
    })
    it('shows no picture it does not have', () => {
        expect(readBackground(JSON.stringify({ shown: 'picture', picture: { ...PICTURE, id: '' } }))).toMatchObject({ shown: 'none', picture: null })
    })
})

describe('a file for a background', () => {
    it('is a picture of a known kind and size', () => {
        expect(pictureProblem({ name: 'a.gif', type: 'image/gif', size: PICTURE_LIMIT })).toBeNull()
        expect(pictureProblem({ name: 'a.mov', type: 'video/quicktime', size: 1 })).toContain('a.mov isn’t a picture')
        expect(pictureProblem({ name: 'a.svg', type: 'image/svg+xml', size: 1 })).toContain('isn’t a picture')
        expect(pictureProblem({ name: 'a.png', type: 'image/png', size: PICTURE_LIMIT + 1 })).toContain('over 20 MB')
    })
    it('is told to be an animation by its first bytes', () => {
        const bytes = (text: string) => new TextEncoder().encode(text)
        expect(isMoving('image/gif', bytes('GIF89a'))).toBe(true)
        expect(isMoving('image/webp', bytes('RIFF....WEBPVP8X..........ANIM'))).toBe(true)
        expect(isMoving('image/webp', bytes('RIFF....WEBPVP8 '))).toBe(false)
        expect(isMoving('image/avif', bytes('....ftypavis'))).toBe(true)
        expect(isMoving('image/avif', bytes('....ftypavif'))).toBe(false)
        expect(isMoving('image/png', bytes('.PNG....IHDR....acTL'))).toBe(true)
        expect(isMoving('image/jpeg', bytes('acTL'))).toBe(false)
    })
})
