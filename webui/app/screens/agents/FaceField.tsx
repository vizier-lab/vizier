import { FacePanel, ImageCropper, type AgentProfile, type SigilSize } from '@vizier/design'
import { useState } from 'react'
import { assetSrc } from '../../lib/fileUrls'
import { uploadFile } from '../../lib/upload'

type Props = {
    agentId: string
    profile: AgentProfile
    /** The uploaded picture's file reference; empty for none. */
    avatarUrl: string
    onChange: (face: { profile: AgentProfile; avatarUrl: string }) => void
    size?: SigilSize
    disabled?: boolean
    label?: string
}

/**
 * An agent's face wherever it is set up: the face panel, the cropper for a picture, and the upload.
 * A picture is uploaded as soon as it is cropped, so it works before the agent exists; the page
 * around it saves the reference with everything else.
 */
export function FaceField({ agentId, profile, avatarUrl, onChange, size, disabled, label }: Props) {
    const [file, setFile] = useState<File>()
    const [problem, setProblem] = useState<string>()
    return (
        <>
            <FacePanel
                agentId={agentId}
                profile={profile}
                imageSrc={assetSrc(avatarUrl)}
                size={size}
                disabled={disabled}
                label={label}
                problem={problem}
                onProfile={(next, dropPicture) => {
                    setProblem(undefined)
                    onChange({ profile: next, avatarUrl: dropPicture ? '' : avatarUrl })
                }}
                onPicture={(f) => {
                    if (!f.type.startsWith('image/')) return setProblem('That file isn’t a picture this browser can open.')
                    setProblem(undefined)
                    setFile(f)
                }}
            />
            {file && (
                <ImageCropper
                    file={file}
                    onCancel={() => setFile(undefined)}
                    onCrop={async (blob) => {
                        try {
                            const up = await uploadFile(new File([blob], 'avatar.png', { type: 'image/png' }))
                            const local = typeof up.content === 'object' && 'local' in up.content ? up.content.local : ''
                            onChange({ profile, avatarUrl: local })
                        } catch (e) {
                            setProblem(e instanceof Error ? `The picture couldn’t be uploaded: ${e.message}` : 'The picture couldn’t be uploaded.')
                        }
                        setFile(undefined)
                    }}
                />
            )}
        </>
    )
}
