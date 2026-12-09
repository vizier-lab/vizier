import type { SessionFileRecord } from '../api/frames'

/** A row in the files list. */
export type StatusRow = { kind: 'file'; key: string; file: SessionFileRecord }

/** How many rows the list shows at once; the panel scrolls for the rest. */
export const PAGE = 25

const matches = (query: string, ...parts: (string | undefined | null)[]) => {
  const q = query.trim().toLowerCase()
  if (!q) return true
  return parts.some((p) => (p ?? '').toLowerCase().includes(q))
}

const IMAGE_EXTENSIONS = new Set(['png', 'jpg', 'jpeg', 'gif', 'webp'])

/** A file's kind for the tabs: `images`, else its extension, else its MIME subtype, else `other`.
 *  A name without a dot has no extension, so it never becomes a kind of its own. */
export function fileKind(f: Pick<SessionFileRecord, 'filename' | 'mime_type'>): string {
  const ext = extensionOf(f.filename)
  if (IMAGE_EXTENSIONS.has(ext) || (!ext && f.mime_type?.startsWith('image/'))) return 'images'
  return fileType(f) ?? 'other'
}

/** What a file's type tag shows: its extension, else its MIME subtype, else nothing. */
export function fileType(f: Pick<SessionFileRecord, 'filename' | 'mime_type'>): string | undefined {
  const ext = extensionOf(f.filename)
  if (ext) return ext
  const sub = f.mime_type?.split(';')[0].split('/')[1]?.trim().toLowerCase()
  return sub && sub !== 'octet-stream' ? sub : undefined
}

function extensionOf(filename: string): string {
  const dot = filename.lastIndexOf('.')
  return dot > 0 ? filename.slice(dot + 1).toLowerCase() : ''
}

/** The file kinds the files tabs count, by extension. */
export function fileKinds(files: SessionFileRecord[]): { value: string; label: string; count: number }[] {
  const counts = new Map<string, number>()
  for (const f of files) {
    const kind = fileKind(f)
    counts.set(kind, (counts.get(kind) ?? 0) + 1)
  }
  return [...counts.entries()]
    .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
    .map(([value, count]) => ({ value, label: value, count }))
}

/** The files a section shows: the query narrows them, the tab picks a kind. */
export function filterFiles(
  files: SessionFileRecord[],
  query: string,
  kind: string | null,
): StatusRow[] {
  const rows: StatusRow[] = []
  for (const f of files) {
    if (kind && fileKind(f) !== kind) continue
    if (!matches(query, f.filename, f.mime_type, f.sender)) continue
    rows.push({ kind: 'file', key: f.id, file: f })
  }
  return rows
}