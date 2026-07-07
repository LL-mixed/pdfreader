const HEX_RE = /^#[0-9a-fA-F]{6}$/;

export function isValidColor(value: string): boolean {
  return HEX_RE.test(value);
}
