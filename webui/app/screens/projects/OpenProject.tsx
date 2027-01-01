import { Button, Dialog, TextField, TextLink } from '@vizier/design'
import { useEffect, useRef, useState } from 'react'
import { useNavigate } from 'react-router'
import { projectHref } from '../../lib/projects'
import { useAgents } from '../../stores/agents'
import { projectHost, useProjects } from '../../stores/projects'

/** Under a fresh chat: the quiet way into a project, where this window can reach one. */
export function OpenProjectLink({ agentId }: { agentId: string }) {
    const available = useProjects((s) => s.available)
    const ask = useProjects((s) => s.askToOpen)
    if (!available) return null
    return (
        <p className="-mt-12 type-small text-faint">
            or{' '}
            <TextLink type="button" onClick={() => ask(agentId)}>
                open a project
            </TextLink>
        </p>
    )
}

/** Chooses the folder an agent works in. Opened from anywhere through the store. */
export function OpenProjectDialog() {
    const agentId = useProjects((s) => s.opening)
    const ask = useProjects((s) => s.askToOpen)
    const agentName = useAgents((s) => s.agents.find((a) => a.agent_id === agentId)?.name ?? agentId)
    const navigate = useNavigate()
    const [folder, setFolder] = useState('')
    const [name, setName] = useState('')
    const [saving, setSaving] = useState(false)
    const [problem, setProblem] = useState<string | null>(null)
    const [picks, setPicks] = useState(false)
    const field = useRef<HTMLInputElement>(null)

    useEffect(() => {
        if (!agentId) return
        setFolder('')
        setName('')
        setProblem(null)
        setSaving(false)
        void projectHost().then((host) => setPicks(!!host.pickFolder))
        // The dialog put the focus on its ×.
        field.current?.focus()
    }, [agentId])

    const open = async () => {
        if (!agentId || !folder.trim() || saving) return
        setSaving(true)
        setProblem(null)
        try {
            const project = await useProjects.getState().open(agentId, folder, name)
            ask(null)
            navigate(projectHref(agentId, project.id))
        } catch (e) {
            setProblem(e instanceof Error ? e.message : 'The folder could not be opened.')
        } finally {
            setSaving(false)
        }
    }
    const pick = async () => {
        const chosen = await (await projectHost()).pickFolder?.()
        if (chosen) setFolder(chosen)
    }
    const onEnter = (e: React.KeyboardEvent) => {
        if (e.key !== 'Enter' || e.nativeEvent.isComposing) return
        e.preventDefault()
        void open()
    }
    const last = folder.trim().replace(/[/\\]+$/, '').split(/[/\\]/).at(-1)
    return (
        <Dialog
            open={!!agentId}
            title="Open a project"
            message={`${agentName} works in the folder you choose, on this computer. What it may do there without asking is set in the project’s own settings file.`}
            confirmLabel="Open"
            confirmDisabled={!folder.trim()}
            confirmLoading={saving}
            onConfirm={() => void open()}
            onCancel={() => ask(null)}
        >
            <TextField
                ref={field}
                mono
                label="Folder"
                placeholder="~/projects/vizier"
                value={folder}
                autoComplete="off"
                autoCapitalize="off"
                spellCheck={false}
                invalid={!!problem}
                helper={problem ?? undefined}
                action={
                    picks ? (
                        <Button size="sm" onClick={() => void pick()}>
                            Browse…
                        </Button>
                    ) : undefined
                }
                onChange={(e) => setFolder(e.target.value)}
                onKeyDown={onEnter}
            />
            <TextField label="Name (optional)" placeholder={last || 'The folder’s name'} value={name} autoComplete="off" onChange={(e) => setName(e.target.value)} onKeyDown={onEnter} />
        </Dialog>
    )
}
