import { describe, expect, it } from 'vitest'
import { serverSettings } from './ServerForm'

const form = { command: '', args: '', uri: '', env: [], headers: [] }

describe('the settings an MCP server form sends', () => {
    it('sends a remote server’s headers, masked ones as they came', () => {
        const headers = [
            { key: 'Authorization', value: '••••a91c' },
            { key: ' X-API-Key ', value: 'secret' },
            { key: '', value: 'left blank' },
        ]
        expect(serverSettings('http', { ...form, uri: ' https://example.com/mcp ', headers })).toEqual({
            transport: 'http',
            uri: 'https://example.com/mcp',
            headers: { Authorization: '••••a91c', 'X-API-Key': 'secret' },
        })
    })

    it('sends an empty map once the last header is removed: the server keeps headers that are left out', () => {
        expect(serverSettings('http', { ...form, uri: 'https://example.com/mcp' })).toHaveProperty('headers', {})
    })

    it('sends a local server’s command, arguments and environment', () => {
        const env = [{ key: 'TOKEN', value: '••••4567' }]
        expect(serverSettings('local', { ...form, command: ' npx ', args: '-y\n\n server ', env })).toEqual({
            transport: 'local',
            command: 'npx',
            args: ['-y', 'server'],
            env: { TOKEN: '••••4567' },
        })
    })

    it('sends a reference to a secret as it is written', () => {
        const headers = [{ key: 'Authorization', value: 'Bearer ${secret:LINEAR_TOKEN}' }]
        expect(serverSettings('http', { ...form, uri: 'https://example.com/mcp', headers }).headers).toEqual({ Authorization: 'Bearer ${secret:LINEAR_TOKEN}' })
    })
})
