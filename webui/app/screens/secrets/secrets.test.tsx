import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import type { SecretStore } from '../../api/endpoints/secrets'
import { secretNote } from './SecretInput'
import { lockReason, type SecretSource } from './SecretsProvider'

const source = (canUse: boolean): SecretSource => ({ scope: 'agent', whose: 'one of Archivist’s secrets', store: {} as SecretStore, canUse, reload: async () => {} })

describe('a connection that uses a secret', () => {
    it('is locked for someone who may not manage secrets, and only then', () => {
        const uses = ['https://x', 'Bearer ${secret:LINEAR_TOKEN}']
        expect(lockReason(source(false), 'this server', uses)).toBe('Locked because this server uses one of Archivist’s secrets, which your role can’t manage.')
        expect(lockReason(source(true), 'this server', uses)).toBeUndefined()
        expect(lockReason(source(false), 'this server', ['••••a91c', '${HOME}', undefined])).toBeUndefined()
        expect(lockReason(null, 'this server', uses)).toBeUndefined()
    })

    it('names the secrets under the field', () => {
        const note = (text: unknown) => renderToStaticMarkup(<>{secretNote(text, 'one of Archivist’s secrets')}</>).replace(/<[^>]+>/g, '')
        expect(note('${secret:A}')).toBe('Uses A, one of Archivist’s secrets.')
        expect(note('Bearer ${secret:A}')).toContain('Uses A, one of Archivist’s secrets.')
        expect(note('${secret:A}${secret:B}${secret:A}')).toContain('Uses A and B.')
        expect(note('typed')).toBe('')
        expect(note(undefined)).toBe('')
    })
})
