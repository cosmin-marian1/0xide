import { emit, listen, type UnlistenFn } from "@tauri-apps/api/event";
import { isTauriRuntime } from "./ipc";

const PROJECT_EVENT = "oxide-project-changed";

/** Anunță celelalte ferestre Tauri (ex. editorul pop-out) că proiectul s-a schimbat. */
export async function broadcastProjectChanged(source = ""): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await emit(PROJECT_EVENT, { source });
  } catch {
    // fereastra fără permisiuni de evenimente nu trebuie să blocheze editarea
  }
}

/** Abonează o fereastră la schimbările de proiect venite din altă fereastră. */
export async function onProjectChanged(
  cb: (source: string) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  try {
    return await listen<{ source?: string }>(PROJECT_EVENT, (event) =>
      cb(event.payload?.source ?? ""),
    );
  } catch {
    return () => {};
  }
}
