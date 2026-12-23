import { app } from "./store";

export function closeWhenMissing(screen: Promise<unknown>, name: string, close: () => void): Promise<void> {
  return screen.then(
    () => undefined,
    () => {
      close();
      app.update((state) => ({ ...state, error: `${name} n'a pas pu être chargée : vérifiez la connexion au serveur, puis réessayez.` }));
    },
  );
}
