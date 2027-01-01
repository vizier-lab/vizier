import { AvatarEditor, Button, Notice, ShuffleFace, TextField, useObjectUrl, type AvatarChoice } from '@vizier/design'
import { useState, type FormEvent } from 'react'
import type { CurrentUser, ProfileChange } from '../../api/endpoints/auth'
import { AuthHeading, useAuthBusy } from '../../layouts/AuthFrame'
import { avatarChange, changeMyProfile } from '../../lib/myProfile'

/** Shown once, to someone whose account is new. Nothing in it has to be answered. */
export function ThisIsYou({ user }: { user: CurrentUser }) {
    // Nothing until they change it: the account's own face needs no saving.
    const [face, setFace] = useState<AvatarChoice>()
    const [before, setBefore] = useState<{ face?: AvatarChoice }>()
    const [name, setName] = useState(user.username)
    const [editing, setEditing] = useState(false)
    const [busy, setBusy] = useState<'skip' | 'save'>()
    const [problem, setProblem] = useState<string>()
    const photo = useObjectUrl(face?.photo)
    useAuthBusy(!!busy)

    const finish = async (how: 'skip' | 'save') => {
        setBusy(how)
        setProblem(undefined)
        try {
            const change: ProfileChange = { welcome_done: true }
            if (how === 'save') {
                const called = name.trim()
                if (called && called !== user.username) change.display_name = called
                if (face) Object.assign(change, await avatarChange(face))
            }
            // The page leads on by itself once the step is answered.
            await changeMyProfile(change)
        } catch (e) {
            setProblem(e instanceof Error ? e.message : 'This could not be saved.')
            setBusy(undefined)
        }
    }

    return (
        <>
            <form
                className="flex flex-col gap-20"
                onSubmit={(e: FormEvent) => {
                    e.preventDefault()
                    void finish('save')
                }}
            >
                <AuthHeading title="This is you">How people and agents here see you. You can change it any time.</AuthHeading>
                {problem && <Notice tone="failed">{problem}</Notice>}
                <ShuffleFace
                    userId={user.user_id}
                    name={name.trim() || user.username}
                    look={face?.look}
                    photoSrc={photo}
                    onShuffle={(look) => {
                        setBefore({ face })
                        setFace({ kind: 'drawn', look })
                    }}
                    onUndo={
                        before &&
                        (() => {
                            setFace(before.face)
                            setBefore(undefined)
                        })
                    }
                    onCustomize={() => setEditing(true)}
                />
                <TextField
                    label="Name"
                    size="lg"
                    value={name}
                    maxLength={60}
                    placeholder={user.username}
                    helper={`You still sign in as ${user.username}.`}
                    onChange={(e) => setName(e.target.value)}
                />
                <div className="flex gap-10">
                    <Button type="button" size="lg" loading={busy === 'skip'} disabled={!!busy} onClick={() => void finish('skip')}>
                        Skip
                    </Button>
                    <Button type="submit" variant="primary" size="lg" className="flex-1" loading={busy === 'save'} disabled={!!busy}>
                        Continue
                    </Button>
                </div>
            </form>
            <AvatarEditor
                open={editing}
                userId={user.user_id}
                name={name.trim() || user.username}
                look={face?.look}
                photo={face?.photo}
                saveLabel="Use this avatar"
                onClose={() => setEditing(false)}
                onSave={(choice) => {
                    setFace(choice)
                    setBefore(undefined)
                    setEditing(false)
                }}
            />
        </>
    )
}
