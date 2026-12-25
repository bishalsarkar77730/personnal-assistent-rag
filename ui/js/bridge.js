const tauri = window.__TAURI__;

export const connected = Boolean(tauri?.core?.invoke && tauri?.event?.listen);

export function reason(error) {
  if (typeof error === "string" && error.trim()) return error;
  if (error?.message) return String(error.message);
  return "Something went wrong and Nova gave no reason.";
}

export async function call(command, args = {}) {
  try {
    return await tauri.core.invoke(command, args);
  } catch (error) {
    throw new Error(reason(error), { cause: error });
  }
}

export const listen = (name, handler) => tauri.event.listen(name, (event) => handler(event.payload));
