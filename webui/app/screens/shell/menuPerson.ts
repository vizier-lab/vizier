import type { CurrentUser } from '../../api/endpoints/auth'
import { assetSrc } from '../../lib/fileUrls'

/** The signed-in person as the rail's and the phone's user menu take them. */
export const menuPerson = (user: CurrentUser | null) => ({
    name: user?.name ?? user?.username ?? '',
    username: user?.username,
    userId: user?.user_id,
    look: user?.look,
    avatarSrc: assetSrc(user?.photo),
    role: user?.role_name,
})
