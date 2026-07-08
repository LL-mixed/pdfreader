import "@testing-library/jest-dom";

// jsdom does not implement IntersectionObserver / ResizeObserver. Several UI
// components may reference them defensively; provide inert stubs so importing
// those code paths never throws under vitest.
class IOStub {
  // eslint-disable-next-line @typescript-eslint/no-unused-vars
  observe(_target: Element): void {
    /* no-op */
  }
  // eslint-disable-next-line @typescript-eslint/no-unused-vars
  unobserve(_target: Element): void {
    /* no-op */
  }
  disconnect(): void {
    /* no-op */
  }
  takeRecords(): IntersectionObserverEntry[] {
    return [];
  }
  root = null;
  rootMargin = "";
  thresholds = [];
}

class ROStub {
  // eslint-disable-next-line @typescript-eslint/no-unused-vars
  observe(_target: Element): void {
    /* no-op */
  }
  // eslint-disable-next-line @typescript-eslint/no-unused-vars
  unobserve(_target: Element): void {
    /* no-op */
  }
  disconnect(): void {
    /* no-op */
  }
}

if (typeof globalThis.IntersectionObserver === "undefined") {
  Object.assign(globalThis, { IntersectionObserver: IOStub });
}
if (typeof globalThis.ResizeObserver === "undefined") {
  Object.assign(globalThis, { ResizeObserver: ROStub });
}
