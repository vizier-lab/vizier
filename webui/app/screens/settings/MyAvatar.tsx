import { AvatarEditor, type AvatarChoice } from '@vizier/design'
import { useState } from 'react'
import type { CurrentUser } from '../../api/endpoints/auth'
import { assetSrc } from '../../lib/fileUrls'
import { avatarChange, changeMyProfile } from '../../lib/myProfile'
import { toast } from '../../stores/toasts'

/** The avatar editor on one's own avatar. It saves by itself, apart from the form behind it. */
export function MyAvatar({ user, open, onClose }: { user: CurrentUser; open: boolean; onClose: () => void }) {
    const [saving, setSaving] = useState(false)
    const [problem, setProblem] = useState<string>()
    const close = () => {
        setProblem(undefined)
        onClose()
    }
    const save = async (choice: AvatarChoice) => {
        setSaving(true)
        setProblem(undefined)
        try {
            await changeMyProfile(await avatarChange(choice))
            close()
            toast.success('Avatar saved')
        } catch (e) {
            setProblem(e instanceof Error ? e.message : 'Your avatar could not be saved.')
        } finally {
            setSaving(false)
        }
    }
    return (
        <AvatarEditor
            open={open}
            userId={user.user_id}
            name={user.name ?? user.username}
            look={user.look}
            photoSrc={assetSrc(user.photo)}
            saving={saving}
            problem={problem}
            onClose={close}
            onSave={(choice) => void save(choice)}
        />
    )
}
