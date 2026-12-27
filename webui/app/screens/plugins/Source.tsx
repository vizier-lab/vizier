import { Button, DropZone, FilterTabs, SwitchRow, TextField } from '@vizier/design'
import { useState } from 'react'
import type { PluginSource } from '../../api/endpoints/plugins'
import { findRefs } from '../../lib/secretRefs'
import { gitSource } from '../../lib/plugins'
import { uploadFile } from '../../lib/upload'
import { SecretInput } from '../secrets/SecretInput'
import { Section, Sections } from '../shared/Entries'

type Kind = 'git' | 'archive' | 'folder'
const KINDS: { value: Kind; label: string }[] = [
    { value: 'git', label: 'Git URL' },
    { value: 'archive', label: 'Archive' },
    { value: 'folder', label: 'Folder' },
]

export type SourceEntered = { kind: Kind; url: string; reference: string; subfolder: string; secret: string; path: string; link: boolean; file?: File }
export const emptySource: SourceEntered = { kind: 'git', url: '', reference: '', subfolder: '', secret: '', path: '', link: false }

export const isEntered = (s: SourceEntered) => (s.kind === 'folder' ? !!s.path.trim() : s.kind === 'archive' ? !!s.file || !!s.url.trim() : !!s.url.trim())

/** Where to fetch from. A file is uploaded first, as any other. */
export async function toSource(s: SourceEntered): Promise<PluginSource> {
    const secret = findRefs(s.secret)[0]?.name ?? ''
    if (s.kind === 'folder') return { kind: s.link ? 'link' : 'folder', path: s.path.trim() }
    if (s.kind === 'git') return gitSource({ ...s, secret })
    if (s.file) {
        const { content } = await uploadFile(s.file)
        const url = 'local' in content ? String(content.local) : ''
        return { kind: 'upload', file: decodeURIComponent(url.split('?')[0].split('/').pop() ?? '') }
    }
    return { kind: 'archive', url: s.url.trim(), secret: secret || undefined }
}

/** Where a plugin comes from. */
export function Source({ value, problem, onChange }: { value: SourceEntered; problem?: string; onChange: (next: SourceEntered) => void }) {
    const set = (next: Partial<SourceEntered>) => onChange({ ...value, ...next })
    const [refused, setRefused] = useState<string>()
    const signIn = (
        <SecretInput
            label="Sign-in"
            value={value.secret}
            invalid={!!value.secret && findRefs(value.secret).length !== 1}
            helper="For private places: choose a global secret. Never put a token in the address."
            onChange={(secret) => set({ secret })}
        />
    )
    return (
        <Sections>
            <Section title="Where it is">
                <FilterTabs aria-label="Kind of source" value={value.kind} onChange={(kind) => set({ kind })} options={KINDS} className="self-start" />
                {value.kind === 'git' && (
                    <>
                        <TextField label="Repository" mono value={value.url} placeholder="https://github.com/harbour/data-guard" invalid={!!problem} helper={problem} onChange={(e) => set({ url: e.target.value })} />
                        <div className="grid gap-14 sm:grid-cols-2">
                            <TextField label="Tag, branch or commit" mono value={value.reference} helper="Empty means the newest tag." onChange={(e) => set({ reference: e.target.value })} />
                            <TextField label="Folder inside it" mono value={value.subfolder} placeholder="Optional" onChange={(e) => set({ subfolder: e.target.value })} />
                        </div>
                        {signIn}
                    </>
                )}
                {value.kind === 'archive' && (
                    <>
                        {value.file ? (
                            <div className="flex items-center gap-12 rounded-md bg-surface px-14 py-10">
                                <span className="min-w-0 flex-1 truncate type-code text-fg">{value.file.name}</span>
                                <Button size="sm" onClick={() => set({ file: undefined })}>
                                    Take out
                                </Button>
                            </div>
                        ) : (
                            <DropZone
                                multiple={false}
                                accept=".zip,.tgz,.tar.gz"
                                onFiles={([file]) => {
                                    const fits = /\.(zip|tgz|tar\.gz)$/i.test(file?.name ?? '')
                                    setRefused(file && !fits ? 'That isn’t a .zip or .tar.gz file.' : undefined)
                                    if (fits) set({ file })
                                }}
                            >
                                Drop a .zip or .tar.gz here, or
                            </DropZone>
                        )}
                        {(refused || (value.file && problem)) && (
                            <p role="alert" className="type-small text-failed-text">
                                {refused ?? problem}
                            </p>
                        )}
                        {!value.file && (
                            <>
                                <TextField label="Or its address" mono value={value.url} placeholder="https://example.com/data-guard-1.4.0.tar.gz" invalid={!!problem} helper={problem} onChange={(e) => set({ url: e.target.value })} />
                                {signIn}
                            </>
                        )}
                    </>
                )}
                {value.kind === 'folder' && (
                    <>
                        <TextField label="Folder on the server" mono value={value.path} placeholder="/home/mira/house-style" invalid={!!problem} helper={problem} onChange={(e) => set({ path: e.target.value })} />
                        <SwitchRow
                            label="Run it in place"
                            helper={value.link ? 'For writing a plugin: it reloads when a file changes.' : 'Off, it is copied, and later changes to the folder do nothing.'}
                            checked={value.link}
                            onCheckedChange={(link) => set({ link })}
                        />
                    </>
                )}
            </Section>
        </Sections>
    )
}
