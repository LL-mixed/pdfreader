/**
 * Tauri IPC mock + Playwright fixture for the E2E suite (design.md:765).
 *
 * The real Tauri runtime exposes `window.__TAURI_INTERNALS__.invoke(cmd, args)`,
 * which `@tauri-apps/api/core`'s `invoke()` delegates to. In the browser-only
 * Vite preview there is no Tauri runtime, so an init script wires
 * `__TAURI_INTERNALS__.invoke` to a Node-side dispatcher exposed via
 * `page.exposeFunction`. Handlers therefore live in Node (TypeScript) — only
 * plain-data args cross the boundary, never functions.
 *
 * Plugin commands (`@tauri-apps/api/window`, `event`, etc.) resolve to benign
 * defaults so the app boots without those plugins: event `listen`/`unlisten`
 * return 0, other window/webview calls resolve to undefined.
 */
import { test as base, expect } from "@playwright/test";

/** Maps a command name to a handler receiving the invoke `args` object. */
export type MockState = Record<string, (args: Record<string, unknown>) => unknown>;

const INIT_SCRIPT = `
(function () {
  window.__TAURI_INTERNALS__ = {
    transformCallback: function () {
      return Math.floor(Math.random() * 1e9);
    },
    invoke: function (cmd, args) {
      return window.__mockInvoke(cmd, args);
    },
    metadata: {
      currentWindow: { label: "main" },
      currentWebview: { label: "main", windowLabel: "main" },
    },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
    unregisterListener: function () {},
  };
})();
`;

export interface TauriApi {
  /** Register/replace mock invoke handlers for the current page. */
  mock: (overrides: MockState) => Promise<void>;
  /** Read the Node-side log of every invoke call so far. */
  log: () => Promise<Array<{ cmd: string; args: Record<string, unknown> }>>;
}

export const test = base.extend<{ tauri: TauriApi }>({
  tauri: async ({ page }, use) => {
    const handlers: MockState = {};
    const log: Array<{ cmd: string; args: Record<string, unknown> }> = [];

    // Node-side dispatcher; the browser's invoke delegates here.
    await page.exposeFunction("__mockInvoke", (cmd: string, args: unknown) => {
      const a = (args ?? {}) as Record<string, unknown>;
      log.push({ cmd, args: a });
      const fn = handlers[cmd];
      if (fn) return fn(a);
      if (cmd === "plugin:event|listen" || cmd === "plugin:event|unlisten") return 0;
      if (cmd.startsWith("plugin:")) return undefined;
      throw new Error(`mock tauri: unhandled command '${cmd}'`);
    });

    await page.addInitScript(INIT_SCRIPT);

    await use({
      mock: (overrides) => {
        Object.assign(handlers, overrides);
        return Promise.resolve();
      },
      log: () => Promise.resolve(log.slice()),
    });
  },
});

export { expect };
