/** What a chosen file is, told by what is in it: a file's name can say anything. */
export type ImportKind = 'agent' | 'app' | 'neither'

const LOCAL_ENTRY = 0x04034b50
const DIRECTORY_ENTRY = 0x02014b50
const DIRECTORY_END = 0x06054b50
/** The end record and the longest comment that can follow it. */
const END_SPAN = 22 + 0xffff
/** How much of a text file is looked at. */
const TEXT_SPAN = 1024 * 1024

const viewOf = async (blob: Blob) => new DataView(await blob.arrayBuffer())

export async function importKind(file: Blob): Promise<ImportKind> {
    if (file.size === 0) return 'neither'
    const head = await viewOf(file.slice(0, 4))
    if (file.size >= 4 && head.getUint32(0, true) === LOCAL_ENTRY) return zipKind(file)
    return (await isText(file)) ? 'agent' : 'neither'
}

/** Reads only the list of names at the end of a zip, so a large file is not loaded to be told apart. */
async function zipKind(file: Blob): Promise<ImportKind> {
    const tail = await viewOf(file.slice(Math.max(0, file.size - END_SPAN)))
    let end = tail.byteLength - 22
    while (end >= 0 && tail.getUint32(end, true) !== DIRECTORY_END) end--
    if (end < 0) return 'neither'
    const size = tail.getUint32(end + 12, true)
    const offset = tail.getUint32(end + 16, true)
    // Only an agent's export grows past what the plain record can say; the server reads it.
    if (tail.getUint16(end + 10, true) === 0xffff || size === 0xffffffff || offset === 0xffffffff) return 'agent'

    const list = await viewOf(file.slice(offset, offset + size))
    const names = new Set<string>()
    const text = new TextDecoder()
    for (let at = 0; at + 46 <= list.byteLength && list.getUint32(at, true) === DIRECTORY_ENTRY; ) {
        const length = list.getUint16(at + 28, true)
        names.add(text.decode(new Uint8Array(list.buffer, at + 46, Math.min(length, list.byteLength - at - 46))))
        at += 46 + length + list.getUint16(at + 30, true) + list.getUint16(at + 32, true)
    }
    if (names.has('vizier-app.json')) return 'app'
    return names.has('Vizierfile') ? 'agent' : 'neither'
}

/** A Vizierfile written by hand. */
async function isText(file: Blob): Promise<boolean> {
    const bytes = new Uint8Array(await file.slice(0, TEXT_SPAN).arrayBuffer())
    if (bytes.includes(0)) return false
    try {
        // Streaming lets a character cut in half by the span pass.
        new TextDecoder('utf-8', { fatal: true }).decode(bytes, { stream: file.size > TEXT_SPAN })
        return true
    } catch {
        return false
    }
}
