/** The source maps that the owner chose on this device. They stay in this browser and are never uploaded. */
export interface MapScope {
  projectId: number;
  release: string;
}

interface StoredMap extends MapScope {
  asset: string;
  text: string;
}

const STORE = 'maps';

function openDatabase(factory: IDBFactory): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = factory.open('pagepatrol-source-maps', 1);
    request.onupgradeneeded = () => {
      request.result.createObjectStore(STORE, { keyPath: ['projectId', 'release', 'asset'] });
    };
    request.onerror = () => reject(new Error('This browser does not let the page store source maps.'));
    request.onsuccess = () => resolve(request.result);
  });
}

async function run<T>(
  mode: IDBTransactionMode,
  action: (store: IDBObjectStore) => IDBRequest<T>,
  factory: IDBFactory,
): Promise<T> {
  const database = await openDatabase(factory);

  try {
    return await new Promise((resolve, reject) => {
      const transaction = database.transaction(STORE, mode);
      const request = action(transaction.objectStore(STORE));
      transaction.oncomplete = () => resolve(request.result);
      transaction.onabort = () => reject(new Error('The source map could not be stored. The browser may be full.'));
    });
  } finally {
    database.close();
  }
}

export async function readMap(scope: MapScope, asset: string, factory = indexedDB): Promise<string | null> {
  const stored = await run<StoredMap | undefined>(
    'readonly',
    (store) => store.get([scope.projectId, scope.release, asset]),
    factory,
  );

  return stored?.text ?? null;
}

export async function storeMap(scope: MapScope, asset: string, text: string, factory = indexedDB): Promise<void> {
  const map: StoredMap = { projectId: scope.projectId, release: scope.release, asset, text };
  await run('readwrite', (store) => store.put(map), factory);
}

export async function forgetMap(scope: MapScope, asset: string, factory = indexedDB): Promise<void> {
  await run('readwrite', (store) => store.delete([scope.projectId, scope.release, asset]), factory);
}

/** Also the maps of files that are not in the open sample. */
export async function forgetRelease(scope: MapScope, factory = indexedDB): Promise<void> {
  // An array sorts after every text, so this range is all files of the release.
  const files = IDBKeyRange.bound([scope.projectId, scope.release], [scope.projectId, scope.release, []]);
  await run('readwrite', (store) => store.delete(files), factory);
}
