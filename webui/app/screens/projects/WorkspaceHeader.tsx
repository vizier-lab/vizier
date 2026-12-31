import { Button, FilterTabs, Floating, IconButton, Menu, MenuDivider, MenuItem, MoreMenu, PageBar, useDismiss } from '@vizier/design'
import { useEffect, useRef, useState } from 'react'
import { newTopicId } from '../../lib/newTopic'
import { UNTITLED } from '../../lib/conversations'
import { changedTotals, type Project, type ProjectBranch } from '../../lib/projects'
import { useMobile } from '../../lib/useMobile'
import { projectHost, useProjects, type MainTab } from '../../stores/projects'
import { toast } from '../../stores/toasts'
import type { ChatHeaderContext } from '../chat/ChatView'
import { NotificationsBell } from '../shared/NotificationsBell'
import { NewBranchDialog } from './NewBranchDialog'
import { useWorkspace } from './workspace'

type Props = { project: Project; chat: ChatHeaderContext; unread: number; onNavigate: (topicId: string) => void }

/** The top of a project's conversation: what it is, the three ways to look at it, and where it works. */
export function WorkspaceHeader({ project, chat, unread, onNavigate }: Props) {
    const { scope, view, workspace } = useWorkspace()
    const change = useProjects.getState().view
    const phone = useMobile()
    const { state } = workspace
    const totals = changedTotals(state?.changed ?? [])
    const title = chat.title === UNTITLED && chat.empty ? 'New conversation' : chat.title
    return (
        <header>
            <PageBar
                wrap
                actions={
                    <>
                        {state?.branch && <BranchMenu branch={state.branch} busy={chat.busy} />}
                        {!!state?.changed.length && (
                            <Button size="sm" title={`${state.changed.length} changed files`} onClick={() => change(scope, { side: 'files', changedOnly: true })}>
                                <span className="type-mono-sm">
                                    <span className="text-live-text">+{totals.added}</span> <span className="text-failed-text">−{totals.removed}</span>
                                </span>
                            </Button>
                        )}
                        <IconButton
                            variant="ghost"
                            icon={view.side ? 'sidebar-expand' : 'sidebar-collapse'}
                            aria-label={view.side ? 'Close the project panel' : 'Open the project panel'}
                            aria-pressed={!!view.side}
                            onClick={() => change(scope, { side: view.side ? null : state?.changed.length ? 'files' : 'spec' })}
                        />
                        <MoreMenu label={`More for ${title}`}>
                            <MenuItem icon="chat-plus" label="New conversation" onClick={() => onNavigate(newTopicId())} />
                            <MenuDivider />
                            <MenuItem icon="trash" tone="danger" label="Delete conversation" onClick={chat.remove} />
                        </MoreMenu>
                        {!phone && <NotificationsBell />}
                    </>
                }
            >
                <h1 className="min-w-0 truncate type-heading text-fg" title={`${title} · ${project.name}`}>
                    {title}
                </h1>
                <FilterTabs<MainTab>
                    aria-label="Workspace"
                    className="shrink-0"
                    options={[
                        { value: 'chat', label: unread > 0 ? `Chat · ${unread > 99 ? '99+' : unread}` : 'Chat' },
                        { value: 'review', label: 'Review' },
                        { value: 'browser', label: 'Browser' },
                    ]}
                    value={view.main}
                    onChange={(main) => change(scope, { main })}
                />
            </PageBar>
        </header>
    )
}

/** The branch the conversation works on: another one, or a new one. */
function BranchMenu({ branch, busy }: { branch: string; busy: boolean }) {
    const { scope, view, workspace } = useWorkspace()
    const [open, setOpen] = useState(false)
    const [making, setMaking] = useState(false)
    const [branches, setBranches] = useState<ProjectBranch[]>([])
    const button = useRef<HTMLSpanElement>(null)
    const menu = useRef<HTMLDivElement>(null)
    useDismiss(open, () => setOpen(false), menu, button)

    useEffect(() => {
        if (!open) return
        let alive = true
        void projectHost()
            .then((host) => host.branches(scope))
            .then((list) => alive && setBranches(list), () => {})
        return () => {
            alive = false
        }
    }, [open, scope])

    const go = async (name: string) => {
        setOpen(false)
        try {
            await (await projectHost()).branch(scope, name, { create: false, worktree: false })
        } catch (e) {
            toast.error(`Couldn't switch to ${name}`, e instanceof Error ? e.message : undefined)
        }
    }
    return (
        <>
            <span ref={button} className="flex min-w-0">
                <Button
                    size="sm"
                    icon="git-branch"
                    trailingIcon="chevron-down"
                    aria-haspopup="menu"
                    aria-expanded={open}
                    title={workspace.state?.worktree ? `${branch}, in a worktree of its own` : branch}
                    onClick={() => setOpen(!open)}
                >
                    <span className={`block truncate type-mono-sm ${view.side ? 'max-w-72 max-lg:max-w-160' : 'max-w-160'}`}>{branch}</span>
                </Button>
            </span>
            {open && (
                <Floating ref={menu} anchor={button} align="end" width={280}>
                    <Menu aria-label="Branches">
                        {branches.map((b) => (
                            <MenuItem key={b.name} icon="git-branch" label={b.name} selected={b.current} meta={b.worktree ? 'worktree' : undefined} disabled={busy && !b.current} onClick={() => (b.current ? setOpen(false) : void go(b.name))} />
                        ))}
                        {busy && <p className="px-10 py-6 type-small text-muted">Wait for this turn to end before you switch.</p>}
                        <MenuDivider />
                        <MenuItem
                            icon="plus"
                            label="New branch…"
                            disabled={busy}
                            onClick={() => {
                                setOpen(false)
                                setMaking(true)
                            }}
                        />
                    </Menu>
                </Floating>
            )}
            {making && <NewBranchDialog from={branch} taken={branches.map((b) => b.name)} onClose={() => setMaking(false)} />}
        </>
    )
}
