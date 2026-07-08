interface CommandErrorLike {
  message?: unknown;
  reason?: unknown;
  suggestion?: unknown;
}

export function formatError(err: unknown): string {
  if (err instanceof Error) {
    return err.message || String(err);
  }
  if (typeof err === "string") {
    return err;
  }
  if (err && typeof err === "object") {
    const e = err as CommandErrorLike;
    const message = typeof e.message === "string" ? e.message : null;
    const reason = typeof e.reason === "string" ? e.reason : null;
    const suggestion = typeof e.suggestion === "string" ? e.suggestion : null;
    const parts = [message ?? reason, suggestion].filter(Boolean);
    if (parts.length > 0) {
      return parts.join(" ");
    }
    try {
      return JSON.stringify(err);
    } catch {
      return "Unknown error";
    }
  }
  return String(err);
}
