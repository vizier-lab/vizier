import { describe, expect, it, vi } from 'vitest'

const mode = vi.hoisted(() => ({ desktop: false, remote: false }))

// The two real transports differ only in how they address a server path, so the mock tells them
// apart the same way: the asset scheme in the desktop window, the API's own origin in a browser.
vi.mock('../api/transport', async (importOriginal) => {
    const actual = await importOriginal<typeof import('../api/transport')>()
    const at = (path: string) => {
        const relative = `${actual.API_BASE}${actual.relativeToApi(path)}`
        return mode.desktop ? `vizier-asset://localhost${relative}` : relative
    }
    return {
        ...actual,
        transport: {
            get authMode() {
                return mode.desktop ? (mode.remote ? 'desktop-remote' : 'desktop') : 'http'
            },
            assetUrl: at,
        },
    }
})

import { assetPath, assetSrc, withSize } from './fileUrls'

describe('the address of a smaller copy', () => {
    it('adds the size beside whatever the address already asks', () => {
        expect(withSize('/files/abc', 'card')).toBe('/files/abc?size=card')
        expect(withSize('/agents/oz/artifacts/a/content?v=3', 'screen')).toBe('/agents/oz/artifacts/a/content?v=3&size=screen')
    })
})

describe('a server file as an element can load it', () => {
    it('leaves a picture on the web, or held inline, as it is', () => {
        for (const desktop of [false, true]) {
            mode.desktop = desktop
            expect(assetSrc('https://cdn.example/a.png')).toBe('https://cdn.example/a.png')
            expect(assetSrc('data:image/png;base64,AAAA')).toBe('data:image/png;base64,AAAA')
        }
        mode.desktop = false
    })

    it('uses the asset scheme in the app on a server too', () => {
        mode.desktop = true
        mode.remote = true
        expect(assetPath('/files/abc')).toBe('vizier-asset://localhost/api/v1/files/abc')
        mode.remote = false
        mode.desktop = false
    })

    it('uses the asset scheme in the desktop app', () => {
        mode.desktop = true
        expect(assetPath('/api/v1/files/abc')).toBe('vizier-asset://localhost/api/v1/files/abc')
        expect(assetPath('/files/abc')).toBe('vizier-asset://localhost/api/v1/files/abc')
    })

    it('uses the API origin in a browser', () => {
        mode.desktop = false
        expect(assetPath('/api/v1/files/abc')).toBe('/api/v1/files/abc')
        expect(assetPath('/files/abc')).toBe('/api/v1/files/abc')
    })

    it('passes a missing path through as undefined', () => {
        expect(assetSrc(null)).toBeUndefined()
        expect(assetSrc('')).toBeUndefined()
        expect(assetSrc('/api/v1/files/abc')).toBe('/api/v1/files/abc')
    })
})
