function finished(transaction: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    transaction.oncomplete = () => resolve();
    transaction.onabort = () => reject(transaction.error);
  });
}

function abandon(transaction: IDBTransaction): void {
  try {
    transaction.abort();
  } catch {
    return;
  }
}

export function storageRefused(cause: unknown): Error {
  const full = cause instanceof DOMException && cause.name === "QuotaExceededError";
  return new Error(
    full
      ? "L'espace de stockage de cet appareil est plein : libérez de la place puis réessayez."
      : "Cet appareil n'a pas pu lire ou enregistrer l'état du chiffrement : rechargez la page puis réessayez.",
    { cause },
  );
}

export function settle<T>(request: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

export async function writeTogether<T>(
  db: IDBDatabase,
  stores: string[],
  durability: IDBTransactionDurability,
  work: (transaction: IDBTransaction) => T | Promise<T>,
): Promise<T> {
  const transaction = db.transaction(stores, "readwrite", { durability });
  const done = finished(transaction);
  done.catch(() => undefined);
  try {
    const result = await work(transaction);
    await done;
    return result;
  } catch (failure) {
    const cause = transaction.error ?? failure;
    abandon(transaction);
    throw storageRefused(cause);
  }
}
