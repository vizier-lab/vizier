import { CommandRun, EmptyState, IconButton, TextField } from '@vizier/design'
import { useEffect, useRef, useState } from 'react'
import { duration } from '../../lib/format'
import { projectHost } from '../../stores/projects'
import { toast } from '../../stores/toasts'
import { useWorkspace } from './workspace'

/** Every command that ran in the folder for this conversation, the agent's and the person's. */
export function TerminalSideTab() {
    const { scope, agentName, workspace } = useWorkspace()
    const { runs, reviews } = workspace
    // The newest is open unless the person closed it; the others as they left them.
    const [toggled, setToggled] = useState<Record<string, boolean>>({})
    const end = useRef<HTMLDivElement>(null)
    const newest = runs.at(-1)
    useEffect(() => {
        if (newest) end.current?.scrollIntoView({ block: 'end' })
    }, [newest?.id, newest?.output, newest?.state]) // eslint-disable-line react-hooks/exhaustive-deps

    if (!runs.length)
        return <EmptyState icon="square-terminal" className="my-auto" title="No commands yet" message={`What ${agentName} runs here is listed with its output. You can run one yourself below.`} />
    return (
        <>
            {runs.map((r) => (
                <CommandRun
                    key={r.id}
                    data-run={r.id}
                    className="shrink-0"
                    command={r.command}
                    state={r.state}
                    exitCode={r.exit_code}
                    duration={r.duration_ms === null ? undefined : duration(r.duration_ms)}
                    by={r.by === 'person' ? 'You' : agentName}
                    reviewed={reviews.find((v) => v.run_id === r.id)?.reason}
                    output={r.output}
                    truncated={r.truncated}
                    open={toggled[r.id] ?? r === newest}
                    onOpenChange={(open) => setToggled((all) => ({ ...all, [r.id]: open }))}
                    onStop={() => void projectHost().then((host) => host.stop(scope, r.id))}
                />
            ))}
            <div ref={end} />
        </>
    )
}

/** Runs a command of the person's own, in the same folder the agent works in. */
export function TerminalInput() {
    const { scope } = useWorkspace()
    const [command, setCommand] = useState('')
    const run = async () => {
        const text = command.trim()
        if (!text) return
        setCommand('')
        try {
            await (await projectHost()).run(scope, text)
        } catch (e) {
            setCommand(text)
            toast.error('The command did not start', e instanceof Error ? e.message : undefined)
        }
    }
    return (
        <form
            className="flex w-full items-center gap-8"
            onSubmit={(e) => {
                e.preventDefault()
                void run()
            }}
        >
            <div className="min-w-0 flex-1">
                <TextField mono aria-label="Command" placeholder="Run a command" autoComplete="off" autoCapitalize="off" spellCheck={false} value={command} onChange={(e) => setCommand(e.target.value)} />
            </div>
            <IconButton type="submit" icon="play" aria-label="Run" disabled={!command.trim()} />
        </form>
    )
}
