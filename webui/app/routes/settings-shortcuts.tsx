import { Button, EmptyState, EntryList, ShortcutRow } from '@vizier/design'
import { useEffect, useRef, useState } from 'react'
import { isDesktop } from '../api/transport'
import { ACTIONS, FIXED, GROUPS, type Action, type ActionId } from '../lib/shortcuts/actions'
import { comboOf, heldOf, isMac, refusal, showKeys } from '../lib/shortcuts/keys'
import { FindBar, Section, Sections, hit } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { GLOBAL, holderOf, keysOf, useShortcuts } from '../stores/shortcuts'

const HINT =
    !isDesktop && !isMac
        ? 'Your browser keeps some keys, such as Ctrl N and Ctrl T.'
        : `Include ${isMac ? '⌘, ⌥ or ⌃' : 'Ctrl or Alt'}, or use a function key.`

/** The row waiting for keys, what is held down, and why the keys pressed weren't taken. */
type Recording = { id: ActionId; held?: string; refused?: string; taken?: { keys: string; by: string } }

export default function SettingsShortcuts() {
    const changed = useShortcuts((s) => s.changed)
    const problem = useShortcuts((s) => s.problem)
    const { setKeys, resetAll } = useShortcuts.getState()
    const [query, setQuery] = useState('')
    const [recording, setRecording] = useState<Recording | null>(null)
    const page = useRef<HTMLDivElement>(null)

    const offered = ACTIONS.filter((a) => isDesktop || !a.desktop)

    const assign = (id: ActionId, keys: string | null) => {
        setKeys(id, keys)
        setRecording(null)
    }
    /** Takes the keys, or says why not. */
    const offer = (id: ActionId, keys: string) => {
        const holder = holderOf(keys, id, useShortcuts.getState().changed, isDesktop)
        const refused = holder?.fixed ? `${showKeys(keys)} is always “${holder.title}”. Choose other keys.` : refusal(keys)
        if (refused) setRecording({ id, held: keys, refused })
        else if (holder) setRecording({ id, held: keys, taken: { keys, by: holder.title } })
        else assign(id, keys)
    }

    const latest = useRef(offer)
    useEffect(() => {
        latest.current = offer
    })
    const id = recording?.id
    useEffect(() => {
        if (!id) return
        const down = (e: KeyboardEvent) => {
            // The buttons under the row still work from the keyboard.
            const plain = !e.ctrlKey && !e.altKey && !e.metaKey
            const onButton = e.target instanceof HTMLElement && !!e.target.closest('[data-recorder-actions]')
            if (plain && (e.key === 'Tab' || (onButton && (e.key === 'Enter' || e.key === ' ')))) return
            // Nothing else hears the keys, or the ones already set would run.
            e.preventDefault()
            e.stopPropagation()
            if (e.key === 'Escape') return setRecording(null)
            if (e.repeat) return
            const keys = comboOf(e)
            if (keys) latest.current(id, keys)
            else setRecording({ id, held: heldOf(e) })
        }
        // Let go without a key: it waits again. Keys it refused stay shown with the reason.
        const up = (e: KeyboardEvent) => setRecording((r) => r && (r.refused || r.taken ? r : { id: r.id, held: heldOf(e) }))
        const press = (e: PointerEvent) => {
            const row = page.current?.querySelector('[data-recording]')
            if (row && !row.contains(e.target as Node)) setRecording(null)
        }
        const leave = () => setRecording(null)
        window.addEventListener('keydown', down, true)
        window.addEventListener('keyup', up, true)
        document.addEventListener('pointerdown', press, true)
        window.addEventListener('blur', leave)
        return () => {
            window.removeEventListener('keydown', down, true)
            window.removeEventListener('keyup', up, true)
            document.removeEventListener('pointerdown', press, true)
            window.removeEventListener('blur', leave)
        }
    }, [id])

    const row = (action: Action) => {
        const keys = keysOf(action.id, changed)
        const isChanged = changed[action.id] !== undefined
        const broken = action.id === GLOBAL && !!keys && problem
        const start = action.keys
        const mine = recording?.id === action.id ? recording : null
        return (
            <ShortcutRow
                key={action.id}
                name={action.title}
                failed={!!broken}
                detail={
                    broken === 'taken'
                        ? `Not working: another program uses ${showKeys(keys!)}`
                        : broken
                          ? 'Not working: this system doesn’t let apps have global shortcuts'
                          : isChanged
                            ? start
                                ? `Was ${showKeys(start)}`
                                : 'Set by you'
                            : action.detail
                }
                keys={keys && showKeys(keys)}
                onRecord={() => !mine && setRecording({ id: action.id })}
                recording={
                    mine
                        ? {
                              held: mine.held && showKeys(mine.held),
                              failed: !!mine.refused,
                              note:
                                  mine.refused ??
                                  (mine.taken ? `${showKeys(mine.taken.keys)} is already “${mine.taken.by}”. Use it here and that one will have no keys.` : HINT),
                              actions: (
                                  <span data-recorder-actions className="flex flex-wrap gap-8">
                                      {mine.taken ? (
                                          <Button size="sm" variant="primary" onClick={() => assign(action.id, mine.taken!.keys)}>
                                              Use it here
                                          </Button>
                                      ) : (
                                          <>
                                              {isChanged && start && (
                                                  <Button size="sm" onClick={() => offer(action.id, start)}>
                                                      Reset to {showKeys(start)}
                                                  </Button>
                                              )}
                                              {keys && (
                                                  <Button size="sm" onClick={() => assign(action.id, null)}>
                                                      Remove keys
                                                  </Button>
                                              )}
                                          </>
                                      )}
                                      <Button size="sm" onClick={() => setRecording(null)}>
                                          Cancel
                                      </Button>
                                  </span>
                              ),
                          }
                        : undefined
                }
            />
        )
    }

    const groups = GROUPS.map((g) => ({
        ...g,
        rows: offered.filter((a) => {
            const keys = keysOf(a.id, changed)
            return a.group === g.group && hit(query, a.title, a.detail, keys && showKeys(keys))
        }),
    })).filter((g) => g.rows.length)
    const fixed = FIXED.filter((f) => hit(query, f.title, f.detail, showKeys(f.keys)))

    return (
        <PageFrame
            title="Shortcuts"
            width="column"
            actions={
                Object.keys(changed).length > 0 && (
                    <Button
                        onClick={() => {
                            setRecording(null)
                            resetAll()
                        }}
                    >
                        Reset all
                    </Button>
                )
            }
        >
            <div ref={page} className="flex flex-col">
                <FindBar
                    label="Find a shortcut"
                    value={query}
                    onValueChange={(next) => {
                        setRecording(null)
                        setQuery(next)
                    }}
                />
                {groups.length || fixed.length ? (
                    <Sections>
                        {groups.map((g) => (
                            <Section key={g.group} title={g.title} description={g.description}>
                                <EntryList aria-label={g.title}>{g.rows.map(row)}</EntryList>
                            </Section>
                        ))}
                        {fixed.length > 0 && (
                            <Section title="Always the same" description="These can’t be changed.">
                                <EntryList aria-label="Always the same">
                                    {fixed.map((f) => (
                                        <ShortcutRow key={f.keys} name={f.title} detail={f.detail} keys={showKeys(f.keys)} />
                                    ))}
                                </EntryList>
                            </Section>
                        )}
                    </Sections>
                ) : (
                    <EmptyState kind="no-results" title="No shortcut matches" message="Try another word, or the keys themselves." className="border-transparent! py-48!" />
                )}
            </div>
        </PageFrame>
    )
}
