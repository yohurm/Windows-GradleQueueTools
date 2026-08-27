import { open } from "@tauri-apps/plugin-dialog";

export async function dialogOpenDirectory(options?: { title?: string }): Promise<string | null> {
  const selected = await open({
    title: options?.title,
    directory: true,
    multiple: false,
  });
  return typeof selected === "string" ? selected : null;
}
