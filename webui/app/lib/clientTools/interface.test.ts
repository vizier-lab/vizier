// lint-tokens-exempt: pins colour values.
import { beforeEach, describe, expect, it, vi } from 'vitest'

vi.mock('../../stores/toasts', () => ({ toast: { error: () => {}, success: () => {}, info: () => {} } }))
vi.mock('../../api/transport', () => ({ transport: { authMode: 'http' }, transportReady: Promise.resolve() }))

const CTX = { callId: 'c1', agentId: 'a', topicId: 't', sendEvent: () => {}, saveState: () => {} }

function fakeBrowser() {
    const store = new Map<string, string>()
    vi.stubGlobal('localStorage', {
        getItem: (k: string) => store.get(k) ?? null,
        setItem: (k: string, v: string) => void store.set(k, v),
        removeItem: (k: string) => void store.delete(k),
    })
    vi.stubGlobal('window', {
        matchMedia: () => ({ matches: true, addEventListener: () => {}, removeEventListener: () => {} }),
        addEventListener: () => {},
        removeEventListener: () => {},
    })
    vi.stubGlobal('document', {
        documentElement: { style: { setProperty: () => {}, removeProperty: () => '' }, setAttribute: () => {}, removeAttribute: () => {} },
        querySelector: () => null,
    })
    vi.stubGlobal('getComputedStyle', () => ({ getPropertyValue: () => '' }))
    return store
}

/** Fresh modules per test, so the store reads this test's storage. */
async function tools() {
    vi.resetModules()
    const { INTERFACE_CATEGORY, INTERFACE_TOOLS } = await import('./interface')
    const { useAppearance } = await import('../../stores/appearance')
    const call = (name: string, args: Record<string, unknown> = {}) => {
        const tool = INTERFACE_TOOLS.find((t) => t.definition.name === name)!
        return Promise.resolve(tool.handle(args, CTX)) as Promise<Record<string, any>>
    }
    return { INTERFACE_CATEGORY, INTERFACE_TOOLS, useAppearance, call }
}

const DARK = { keys: { content: '#1e1e2e', frame: '#181825', text: '#cdd6f4', accent: '#cba6f7' } }

beforeEach(() => {
    vi.unstubAllGlobals()
})

describe('the interface declarations', () => {
    it('pass the limits core checks', async () => {
        const { INTERFACE_CATEGORY, INTERFACE_TOOLS } = await tools()
        const NAME = /^[a-z][a-z0-9_]*$/
        expect(INTERFACE_CATEGORY.name).toMatch(NAME)
        expect(new TextEncoder().encode(INTERFACE_CATEGORY.description).length).toBeLessThanOrEqual(512)
        expect(new Set(INTERFACE_TOOLS.map((t) => t.definition.name)).size).toBe(INTERFACE_TOOLS.length)
        for (const { definition } of INTERFACE_TOOLS) {
            expect(definition.name).toMatch(NAME)
            expect(definition.category).toBe('interface')
            expect(definition.input_schema.type).toBe('object')
            expect(new TextEncoder().encode(definition.description).length).toBeLessThanOrEqual(2048)
            expect(JSON.stringify(definition.input_schema).length).toBeLessThanOrEqual(16 * 1024)
            expect(JSON.stringify(definition.output_schema ?? {}).length).toBeLessThanOrEqual(16 * 1024)
        }
    })

    it('are declared on a request with their category', async () => {
        const { INTERFACE_CATEGORY, INTERFACE_TOOLS } = await tools()
        const { registerClientCategory, registerClientTool, declaredClientTools } = await import('../clientTools')
        registerClientCategory(INTERFACE_CATEGORY)
        for (const tool of INTERFACE_TOOLS) registerClientTool(tool)
        const declared = declaredClientTools()
        expect(declared.client_categories).toContainEqual(INTERFACE_CATEGORY)
        expect(declared.client_tools.filter((t) => t.category === 'interface').map((t) => t.name)).toEqual([
            'list_themes',
            'get_theme',
            'create_theme',
            'update_theme',
            'apply_theme',
            'get_background',
            'set_background',
        ])
    })
})

describe('the theme tools', () => {
    it('list the themes and the one on screen', async () => {
        fakeBrowser()
        const { call } = await tools()
        const listed = await call('list_themes')
        expect(listed.current).toMatchObject({ id: 'vizier', mode: 'system', showing: 'dark' })
        expect(listed.themes.some((t: { id: string; kind: string }) => t.id === 'vizier' && t.kind === 'preset')).toBe(true)
        expect(listed.custom_count).toBe(0)
    })

    it('get the theme on screen by default, with every role', async () => {
        fakeBrowser()
        const { call } = await tools()
        const theme = await call('get_theme')
        expect(theme.id).toBe('vizier')
        expect(theme.dark.roles['bg/panel']).toMatch(/^#[0-9a-f]{6}$/)
        expect(Object.keys(theme.dark.keys)).toContain('accent')
    })

    it('create a theme from key colors, save it and apply it', async () => {
        const storage = fakeBrowser()
        const { call, useAppearance } = await tools()
        const made = await call('create_theme', { name: ' Mocha ', dark: { ...DARK, keys: { ...DARK.keys, live: '#A6E3A1' } }, apply: true })
        expect(made).toMatchObject({ name: 'Mocha', applied: true, current: { id: made.id, name: 'Mocha', showing: 'dark' } })
        expect(made.id).toMatch(/^custom-/)
        const saved = useAppearance.getState().customs.find((s) => s.id === made.id)!
        expect(saved.light).toBeUndefined()
        expect(saved.dark!.keys).toMatchObject({ content: '#1e1e2e', live: '#a6e3a1' })
        expect(storage.get('vizier.schemes')).toContain(made.id)
        expect(storage.get('vizier.scheme')).toBe(made.id)
    })

    it('keep a role given by hand when a key changes later', async () => {
        fakeBrowser()
        const { call, useAppearance } = await tools()
        const made = await call('create_theme', { name: 'Mine', dark: { ...DARK, roles: { 'bg/surface': '#222233' } } })
        await call('update_theme', { id: made.id, dark: { keys: { content: '#101018' } } })
        const dark = useAppearance.getState().customs.find((s) => s.id === made.id)!.dark!
        expect(dark.keys.content).toBe('#101018')
        expect(dark.roles['bg/panel']).toBe('#101018')
        expect(dark.roles['bg/surface']).toBe('#222233')
    })

    it('rename a theme and add the variant it lacks', async () => {
        fakeBrowser()
        const { call, useAppearance } = await tools()
        const made = await call('create_theme', { name: 'Mine', dark: DARK })
        const updated = await call('update_theme', { id: made.id, name: 'Ours', light: { keys: { accent: '#7c3aed' } } })
        expect(updated.name).toBe('Ours')
        const scheme = useAppearance.getState().customs.find((s) => s.id === made.id)!
        expect(scheme.light!.keys.accent).toBe('#7c3aed')
        expect(scheme.dark!.keys.content).toBe('#1e1e2e')
    })

    it('report colors that are hard to read', async () => {
        fakeBrowser()
        const { call } = await tools()
        const made = await call('create_theme', { name: 'Murky', dark: { keys: { content: '#333333', text: '#3a3a3a' } } })
        expect(made.problems.some((p: string) => p.startsWith('dark: Text on content'))).toBe(true)
    })

    it.each([
        [{ name: 'X' }, 'give light, dark or both'],
        [{ name: 'X', dark: { keys: { content: 'red' } } }, 'dark.keys.content: "red" isn\'t a color'],
        [{ name: 'X', dark: { keys: { background: '#000000' } } }, 'dark.keys: "background" isn\'t a key color'],
        [{ name: 'X', dark: { roles: { 'bg/nope': '#000000' } } }, 'dark.roles: "bg/nope" isn\'t a role'],
        [{ name: 'X', dark: { colors: {} } }, 'dark'],
        [{ name: 'Vizier', dark: DARK }, 'That name is already taken'],
        [{ name: '', dark: DARK }, 'Enter a theme name'],
    ])('refuse to create %j', async (args, message) => {
        fakeBrowser()
        const { call, useAppearance } = await tools()
        await expect(call('create_theme', args)).rejects.toThrow(message)
        expect(useAppearance.getState().customs).toEqual([])
    })

    it('refuse to change a built-in theme or one that does not exist', async () => {
        fakeBrowser()
        const { call } = await tools()
        await expect(call('update_theme', { id: 'vizier', name: 'Mine' })).rejects.toThrow("built-in theme and can't be changed")
        await expect(call('update_theme', { id: 'custom-gone' })).rejects.toThrow('no theme has the id "custom-gone"')
    })

    it('apply a theme and a mode', async () => {
        const storage = fakeBrowser()
        const { call } = await tools()
        const made = await call('create_theme', { name: 'Both', dark: DARK, light: { keys: { accent: '#7c3aed' } } })
        const applied = await call('apply_theme', { id: made.id, mode: 'light' })
        expect(applied.current).toMatchObject({ id: made.id, mode: 'light', showing: 'light' })
        expect(storage.get('vizier.theme')).toBe('light')
        const back = await call('apply_theme', { id: 'vizier', mode: 'system' })
        expect(back.current).toMatchObject({ id: 'vizier', mode: 'system' })
        expect(storage.has('vizier.scheme')).toBe(false)
    })

    it('refuse to apply nothing or an unknown theme', async () => {
        fakeBrowser()
        const { call } = await tools()
        await expect(call('apply_theme')).rejects.toThrow('give id, mode or both')
        await expect(call('apply_theme', { id: 'nope' })).rejects.toThrow('no theme has the id "nope"')
        await expect(call('apply_theme', { mode: 'dim' })).rejects.toThrow('mode')
    })
})
