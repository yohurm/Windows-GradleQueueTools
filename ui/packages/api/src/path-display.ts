/** 展示用缩短路径，语义对齐 `gradle_queue::shorten_project_path`。 */

export function splitPathEnds(path: string): { head: string; tail: string } {
  if (!path) return { head: "", tail: "" };
  const i = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  if (i < 0) return { head: "", tail: path };
  return { head: path.slice(0, i + 1), tail: path.slice(i + 1) };
}

export function shortenProjectPath(raw: string): string {
  if (!raw) return "";
  const normalized = raw.replace(/\//g, "\\");
  const normals = normalized.split("\\").filter((part) => part.length > 0 && part !== ".");
  if (normals.length <= 2) return normalized;
  const drive = /^[A-Za-z]:$/.test(normals[0] ?? "") ? `${normals[0]}\\` : "";
  const first = drive ? (normals[1] ?? "") : (normals[0] ?? "");
  const last = normals[normals.length - 1] ?? "";
  return `${drive}${first}\\...\\${last}`;
}
