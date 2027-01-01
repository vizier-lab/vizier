import { MockupActions, MockupCard, MockupStatus } from '@vizier/design'
import type { ProjectSpec, SpecMockup } from '../../../lib/projects'
import { projectHost, useProjects } from '../../../stores/projects'
import { useOpenInBrowser, useSpec } from '../useSpec'
import { useWorkspace } from '../workspace'
import { HtmlThumbnail } from './HtmlDocument'
import { answerNote, useAnswer } from './useAnswer'

function useMockupAnswer(specPath: string, m: SpecMockup) {
    const { scope } = useWorkspace()
    const { busy, approve, ask, form } = useAnswer({
        name: m.name,
        tellAgent: (words) => `Change the mockup “${m.name}” (${m.path ?? m.target}): ${words}`,
        record: async (words) => (await projectHost()).answerMockup(scope, specPath, m, words),
    })
    return { actions: { state: m.state, busy, onApprove: approve, onAskForChanges: ask }, note: form }
}

/** Opens a mockup where it can be looked at: a file in Review, an address in the Browser tab. */
export function useOpenMockup() {
    const { scope } = useWorkspace()
    const { show, openPage } = useProjects.getState()
    return (m: SpecMockup) => (m.path ? show(scope, m.path) : openPage(scope, m.target))
}

/** A mockup in its story, with a small picture of it. */
export function StoryMockup({ spec, mockup: m }: { spec: ProjectSpec; mockup: SpecMockup }) {
    const open = useOpenMockup()
    const browse = useOpenInBrowser()
    const { path } = m
    const { actions, note } = useMockupAnswer(spec.path, m)
    return (
        <div data-mockup={m.target} className="flex flex-col gap-12 py-8">
            <MockupCard
                name={m.name}
                source={m.path ? m.target : m.target.replace(/^https?:\/\//, '')}
                note={answerNote(m)}
                preview={m.path && m.state !== 'missing' ? <HtmlThumbnail path={m.path} version={m.sha256} width={180} height={112} /> : undefined}
                onOpen={() => open(m)}
                onOpenInBrowser={path && browse ? () => browse(path) : undefined}
                {...actions}
            />
            {note}
        </div>
    )
}

/** Over an opened mockup: what it is of, and the answer to it. Nothing for any other page. */
export function MockupBar({ path }: { path: string }) {
    const { view } = useWorkspace()
    const { value: spec } = useSpec(view.spec)
    const m = spec?.mockups.find((m) => m.path === path)
    return spec && m ? <Bar spec={spec} mockup={m} /> : null
}

function Bar({ spec, mockup: m }: { spec: ProjectSpec; mockup: SpecMockup }) {
    const { scope } = useWorkspace()
    const { actions, note } = useMockupAnswer(spec.path, m)
    const story = spec.stories.find((s) => s.id === m.story)
    return (
        <div className="flex shrink-0 flex-col gap-10 px-16 pb-10 sm:px-24">
            <div className="flex flex-wrap items-center gap-x-12 gap-y-8">
                <div className="flex min-w-160 flex-1 flex-col items-start">
                    <span className="type-ui-strong text-fg">{m.name}</span>
                    <button type="button" className="truncate rounded-xs type-small text-faint hover:text-fg hover:underline" onClick={() => useProjects.getState().show(scope, spec.path, { heading: story?.id })}>
                        {story ? `${story.id} · ${story.title}` : spec.title}
                    </button>
                </div>
                <MockupStatus state={m.state} note={answerNote(m)} />
                <MockupActions {...actions} />
            </div>
            {note}
        </div>
    )
}
