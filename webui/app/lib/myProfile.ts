import type { AvatarChoice } from '@vizier/design'
import { saveMyProfile, type Profile, type ProfileChange } from '../api/endpoints/auth'
import { usePeople } from '../stores/people'
import { useSession } from '../stores/session'
import { uploadFile } from './upload'

/** The id of an uploaded file, from the address the server answers with. */
const fileId = (url: string) => decodeURIComponent(url.split('?')[0]!.split('/').pop()!)

/** An avatar as the profile takes it, after sending its photo when that is new. */
export async function avatarChange({ kind, look, photo }: AvatarChoice): Promise<ProfileChange> {
    if (kind === 'drawn' || !photo) return { look, avatar: kind }
    const sent = await uploadFile(new File([photo], 'avatar.png', { type: photo.type }))
    if (!('local' in sent.content)) throw new Error('The photo could not be sent.')
    return { look, avatar: 'photo', photo_upload: fileId(sent.content.local) }
}

/** Saves changes to one's own profile; every screen shows them at once. */
export async function changeMyProfile(change: ProfileChange): Promise<Profile> {
    const saved = await saveMyProfile(change)
    const { user } = useSession.getState()
    if (user) {
        const shown = { name: saved.display_name || user.username, look: saved.look, photo: saved.photo }
        useSession.setState({ user: { ...user, ...shown, welcome: saved.welcome } })
        usePeople.getState().put({ user_id: user.user_id, username: user.username, role_name: user.role_name, bio: saved.bio, ...shown })
    }
    return saved
}
