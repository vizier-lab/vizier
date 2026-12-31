import { TextField, Textarea } from '@vizier/design'
import type { AgentDraft } from '../../../lib/agentDraft'
import { slugOf } from '../../../lib/agentForm'
import { GUIDED_EXAMPLES } from '../../../lib/guidedExamples'
import { FaceField } from '../FaceField'

type Props = { draft: AgentDraft; onDraft: (d: AgentDraft) => void; errors: Record<string, string> }

/** Guided's first page: the name and face, one line about it, and what the agent is for (its prompt). */
export function WhoPage({ draft, onDraft, errors }: Props) {
    const f = draft.form
    const set = (patch: Partial<AgentDraft['form']>) => onDraft({ ...draft, form: { ...f, ...patch } })
    return (
        <>
            <div className="flex items-start gap-12">
                <FaceField size="tile" agentId={f.agentId} profile={f.profile} avatarUrl={f.avatarUrl} onChange={({ profile, avatarUrl }) => set({ profile, avatarUrl })} />
                <div className="flex min-w-0 flex-1 flex-col gap-6">
                    <TextField
                        aria-label="Name"
                        placeholder="Name"
                        autoComplete="off"
                        autoFocus
                        value={f.name}
                        invalid={!!errors.name}
                        helper={errors.name ?? errors.agentId ?? (f.agentId ? `Its ID is ${f.agentId}, fixed once created.` : undefined)}
                        onChange={(e) => {
                            const name = e.target.value
                            onDraft({ ...draft, form: { ...f, name, agentId: draft.idEdited ? f.agentId : slugOf(name) } })
                        }}
                    />
                </div>
            </div>
            <TextField label="In one line" value={f.description} placeholder="Optional. A short description of the agent." onChange={(e) => set({ description: e.target.value })} />
            <div className="flex flex-col gap-10">
                <Textarea
                    label="What should it help you with, and how?"
                    placeholder="Say what it is for and how it should answer."
                    rows={3}
                    value={f.systemPrompt}
                    invalid={!!errors.systemPrompt}
                    helper={errors.systemPrompt}
                    onChange={(e) => set({ systemPrompt: e.target.value })}
                />
                <div role="group" aria-label="Examples" className="flex flex-wrap gap-6">
                    {Object.entries(GUIDED_EXAMPLES).map(([label, example]) => (
                        <button
                            key={label}
                            type="button"
                            onClick={() => set({ description: example.line, systemPrompt: example.prompt })}
                            className="h-28 rounded-md border border-border px-10 type-small text-muted hover:bg-raised hover:text-fg focus-visible:outline-2 focus-visible:outline-live max-sm:h-36"
                        >
                            {label}
                        </button>
                    ))}
                </div>
            </div>
        </>
    )
}
