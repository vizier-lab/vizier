// The person's background picture, in the browser's own database: too big for local storage.

const DATABASE = 'vizier'
const STORE = 'background'

function open(): Promise<IDBDatabase> {
    return new Promise((resolve, reject) => {
        const request = indexedDB.open(DATABASE, 1)
        request.onupgradeneeded = () => request.result.createObjectStore(STORE)
        request.onsuccess = () => resolve(request.result)
        request.onerror = () => reject(request.error)
    })
}

async function run<T>(mode: IDBTransactionMode, work: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> {
    const db = await open()
    try {
        return await new Promise<T>((resolve, reject) => {
            const transaction = db.transaction(STORE, mode)
            const request = work(transaction.objectStore(STORE))
            transaction.oncomplete = () => resolve(request.result)
            transaction.onerror = () => reject(transaction.error)
            transaction.onabort = () => reject(transaction.error)
        })
    } finally {
        db.close()
    }
}

export const pictureStore = {
    get: async (id: string) => ((await run('readonly', (s) => s.get(id))) as Blob | undefined) ?? null,
    put: (id: string, file: Blob) => run('readwrite', (s) => s.put(file, id)),
    delete: (id: string) => run('readwrite', (s) => s.delete(id)),
}
