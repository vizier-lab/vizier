import { Dialog, Radio, TextField } from '@vizier/design'
import { useEffect, useRef, useState } from 'react'
import { projectHost } from '../../stores/projects'
import { useWorkspace } from './workspace'

/** Spaces are typed where a branch has dashes, and the rest git would refuse. */
const branchName = (text: string) => text.trim().replace(/\s+/g, '-')
const REFUSED = /(^[-/.])|(\.\.)|[~^:?*[\\\x00-\x1f]|(\/\/)|(@\{)|(\.lock$)|([/.]$)/

/** A branch for this conversation, with the folder to itself or not. */
export function NewBranchDialog({ from, taken, onClose }: { from: string; taken: string[]; onClose: () => void }) {
    const { scope } = useWorkspace()
    const [text, setText] = useState('')
    const [worktree, setWorktree] = useState(true)
    const [saving, setSaving] = useState(false)
    const [problem, setProblem] = useState<string | null>(null)
    const field = useRef<HTMLInputElement>(null)
    // The dialog put the focus on its ×.
    useEffect(() => field.current?.focus(), [])

    const name = branchName(text)
    const wrong = !name ? null : taken.includes(name) ? 'There is a branch of that name already.' : REFUSED.test(name) ? 'Git doesn’t take that name.' : null
    const create = async () => {
        if (!name || wrong || saving) return
        setSaving(true)
        setProblem(null)
        try {
            await (await projectHost()).branch(scope, name, { create: true, worktree })
            onClose()
        } catch (e) {
            setProblem(e instanceof Error ? e.message : 'The branch was not made.')
            setSaving(false)
        }
    }
    return (
        <Dialog open title="New branch" message={`It starts from ${from}.`} confirmLabel="Create" confirmDisabled={!name || !!wrong} confirmLoading={saving} onConfirm={() => void create()} onCancel={onClose}>
            <TextField
                ref={field}
                mono
                label="Name"
                value={text}
                autoComplete="off"
                autoCapitalize="off"
                spellCheck={false}
                invalid={!!(wrong ?? problem)}
                helper={wrong ?? problem ?? (name !== text.trim() ? `Made as ${name}` : undefined)}
                onChange={(e) => setText(e.target.value)}
                onKeyDown={(e) => {
                    if (e.key !== 'Enter' || e.nativeEvent.isComposing) return
                    e.preventDefault()
                    void create()
                }}
            />
            <fieldset className="flex flex-col gap-12">
                <legend className="pb-8 type-small-medium text-muted">Where</legend>
                <div className="flex flex-col gap-4">
                    <Radio name="where" label="In a worktree of its own" checked={worktree} onChange={() => setWorktree(true)} />
                    <p className="pl-24 type-small text-muted">Other conversations and your editor keep the folder as it is. What isn’t committed stays there.</p>
                </div>
                <div className="flex flex-col gap-4">
                    <Radio name="where" label="Switch the branch here" checked={!worktree} onChange={() => setWorktree(false)} />
                    <p className="pl-24 type-small text-muted">Everything that works in this folder moves with it, along with your uncommitted changes.</p>
                </div>
            </fieldset>
        </Dialog>
    )
}
