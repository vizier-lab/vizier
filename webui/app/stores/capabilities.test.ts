// @vitest-environment happy-dom
import { act, createElement } from 'react'
import { createRoot } from 'react-dom/client'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import * as api from '../api/endpoints/utils'
import { useCapabilities, useCapability } from './capabilities'

vi.mock('../api/endpoints/utils', () => ({ getCapabilities: vi.fn() }))

beforeEach(() => {
    vi.clearAllMocks()
    useCapabilities.setState({ apps: false, features: null, loaded: false })
})

describe('build capabilities', () => {
    it('knows what the build has once loaded', async () => {
        vi.mocked(api.getCapabilities).mockResolvedValueOnce({ apps: true, features: ['addon/docker', 'channel/telegram'], version: '0.18.0', flavour: 'custom' })
        await useCapabilities.getState().load()
        const { apps, loaded, has } = useCapabilities.getState()
        expect({ apps, loaded }).toEqual({ apps: true, loaded: true })
        expect(has('channel/telegram')).toBe(true)
        expect(has('channel/discord')).toBe(false)
    })

    it('counts everything as there when an older server sends no features', async () => {
        vi.mocked(api.getCapabilities).mockResolvedValueOnce({ apps: false })
        await useCapabilities.getState().load()
        expect(useCapabilities.getState().features).toBeNull()
        expect(useCapabilities.getState().has('channel/discord')).toBe(true)
    })

    it('counts everything as there when the route is missing', async () => {
        vi.mocked(api.getCapabilities).mockRejectedValueOnce(new Error('404'))
        await useCapabilities.getState().load()
        expect(useCapabilities.getState()).toMatchObject({ apps: false, features: null, loaded: true })
        expect(useCapabilities.getState().has('provider/media')).toBe(true)
    })

    it('useCapability follows the store', () => {
        ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
        function Docker() {
            return useCapability('addon/docker') ? 'docker' : 'none'
        }
        const host = document.createElement('div')
        const root = createRoot(host)
        act(() => root.render(createElement(Docker)))
        expect(host.textContent).toBe('docker')
        act(() => useCapabilities.setState({ features: ['channel/discord'] }))
        expect(host.textContent).toBe('none')
        act(() => useCapabilities.setState({ features: ['addon/docker'] }))
        expect(host.textContent).toBe('docker')
        act(() => root.unmount())
    })
})
