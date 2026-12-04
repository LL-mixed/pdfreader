export function documentName(path: string): string {
  const segments = path.startsWith("/") ? path.split("/") : path.split(/[\\/]/);
  return segments.pop() || "PDF";
}
