import { describe, expect, it } from 'vitest'
import { importKind } from './importKind'

/** A zip of empty, stored entries: enough of the format for the list of names to be read. */
function zip(names: string[], comment = ''): File {
    const text = new TextEncoder()
    const bytes: number[] = []
    const u16 = (n: number) => bytes.push(n & 0xff, (n >>> 8) & 0xff)
    const u32 = (n: number) => (u16(n & 0xffff), u16(n >>> 16))
    const offsets = names.map((name) => {
        const at = bytes.length
        u32(0x04034b50), u16(20), u16(0), u16(0), u32(0), u32(0), u32(0), u32(0), u16(name.length), u16(0)
        bytes.push(...text.encode(name))
        return at
    })
    const directory = bytes.length
    names.forEach((name, i) => {
        u32(0x02014b50), u16(20), u16(20), u16(0), u16(0), u32(0), u32(0), u32(0), u32(0)
        u16(name.length), u16(0), u16(0), u16(0), u16(0), u32(0), u32(offsets[i])
        bytes.push(...text.encode(name))
    })
    const size = bytes.length - directory
    u32(0x06054b50), u16(0), u16(0), u16(names.length), u16(names.length), u32(size), u32(directory), u16(comment.length)
    bytes.push(...text.encode(comment))
    return new File([new Uint8Array(bytes)], 'x.vz')
}

const file = (content: string | Uint8Array<ArrayBuffer>, name = 'Vizierfile') => new File([content], name)

describe('what a chosen file is', () => {
    it('tells an app from an agent by what is listed, whatever the file is called', async () => {
        expect(await importKind(zip(['Vizierfile', 'data/memories.jsonl']))).toBe('agent')
        expect(await importKind(zip(['manifest.json', 'Vizierfile'], 'a comment'))).toBe('agent')
        expect(await importKind(zip(['vizier-app.json', 'data.sqlite']))).toBe('app')
    })

    it('takes a Vizierfile written as text', async () => {
        expect(await importKind(file('---\nname: Scout\n---\nHello.\n'))).toBe('agent')
    })

    it('takes long text whose last character is cut by how much is read', async () => {
        expect(await importKind(file('a'.repeat(1024 * 1024 - 1) + 'é and more'))).toBe('agent')
    })

    it('takes nothing else', async () => {
        expect(await importKind(zip(['notes.txt']))).toBe('neither')
        expect(await importKind(zip(['nested/Vizierfile']))).toBe('neither')
        expect(await importKind(file(new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0, 1, 2, 3]), 'a.vz'))).toBe('neither')
        expect(await importKind(file(new Uint8Array([0xff, 0xfe, 0xfd]), 'a.vz'))).toBe('neither')
        expect(await importKind(file(new Uint8Array([0x50, 0x4b, 0x03, 0x04, 1, 2, 3]), 'broken.vz'))).toBe('neither')
        expect(await importKind(file('', 'empty.vz'))).toBe('neither')
    })
})
