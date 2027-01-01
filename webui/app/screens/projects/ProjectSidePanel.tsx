import { FilterTabs } from '@vizier/design'
import { useProjects, type SideTab } from '../../stores/projects'
import { SidePanel } from '../shared/SidePanel'
import { FilesSideTab } from './FilesSideTab'
import { SpecSideTab } from './SpecSideTab'
import { TerminalInput, TerminalSideTab } from './TerminalSideTab'
import { useWorkspace } from './workspace'

const TABS: { value: SideTab; label: string }[] = [
    { value: 'spec', label: 'Project' },
    { value: 'files', label: 'Files' },
    { value: 'terminal', label: 'Terminal' },
]

/** What the project holds, beside whatever the main area shows. */
export function ProjectSidePanel({ name }: { name: string }) {
    const { scope, view } = useWorkspace()
    const { side } = view
    const go = (next: SideTab | null) => useProjects.getState().view(scope, { side: next })
    return (
        <SidePanel
            open={side !== null}
            standing
            title={name}
            onClose={() => go(null)}
            bar={<FilterTabs<SideTab> aria-label="Project panel" className="self-start" options={TABS} value={side ?? 'files'} onChange={go} />}
            footer={side === 'terminal' ? <TerminalInput /> : undefined}
        >
            {side === 'spec' ? <SpecSideTab /> : side === 'terminal' ? <TerminalSideTab /> : <FilesSideTab />}
        </SidePanel>
    )
}
