import { isMoving, pictureProblem } from './background'

/** The longest side a still picture is kept at: more than a page shows, and a photo has far more. */
const LONGEST = 2880

export type PreparedPicture = { file: Blob; width: number; height: number; moving: boolean }

/**
 * A file made ready to be a background: checked, measured, and a large still one made smaller so it
 * costs little to draw. Throws with what is wrong, in words for the person.
 */
export async function preparePicture(file: File): Promise<PreparedPicture> {
    const problem = pictureProblem(file)
    if (problem) throw new Error(problem)
    const moving = isMoving(file.type, new Uint8Array(await file.slice(0, 64 * 1024).arrayBuffer()))
    let bitmap: ImageBitmap
    try {
        bitmap = await createImageBitmap(file)
    } catch {
        throw new Error(`${file.name} couldn’t be opened. It may be damaged.`)
    }
    const { width, height } = bitmap
    try {
        const scale = LONGEST / Math.max(width, height)
        if (moving || scale >= 1) return { file, width, height, moving }
        const canvas = document.createElement('canvas')
        canvas.width = Math.round(width * scale)
        canvas.height = Math.round(height * scale)
        const pen = canvas.getContext('2d')
        if (!pen) return { file, width, height, moving }
        pen.imageSmoothingQuality = 'high'
        pen.drawImage(bitmap, 0, 0, canvas.width, canvas.height)
        const smaller = await new Promise<Blob | null>((done) => canvas.toBlob(done, 'image/webp', 0.9))
        return smaller ? { file: smaller, width: canvas.width, height: canvas.height, moving } : { file, width, height, moving }
    } finally {
        bitmap.close()
    }
}
