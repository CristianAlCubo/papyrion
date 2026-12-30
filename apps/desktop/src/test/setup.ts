import '@testing-library/jest-dom/vitest';

// jsdom does not implement ResizeObserver, which CodeMirror / layout effects may touch.
if (typeof globalThis.ResizeObserver === 'undefined') {
  class ResizeObserverStub {
    observe(): void {
      // no-op for jsdom
    }
    unobserve(): void {
      // no-op for jsdom
    }
    disconnect(): void {
      // no-op for jsdom
    }
  }
  globalThis.ResizeObserver = ResizeObserverStub;
}

// jsdom lacks Path2D (used at module load time by @excalidraw/excalidraw).
if (typeof globalThis.Path2D === 'undefined') {
  class Path2DStub {
    constructor(..._args: unknown[]) {
      void _args;
    }
  }
  (globalThis as unknown as { Path2D: unknown }).Path2D = Path2DStub;
}

// jsdom lacks Range layout APIs used by CodeMirror's measurement pass.
if (typeof Range !== 'undefined') {
  const rangeProto = Range.prototype as unknown as Record<string, unknown>;
  if (typeof rangeProto.getClientRects !== 'function') {
    rangeProto.getClientRects = () => [] as unknown as DOMRectList;
  }
  if (typeof rangeProto.getBoundingClientRect !== 'function') {
    rangeProto.getBoundingClientRect = () => new DOMRect(0, 0, 0, 0);
  }
}

if (typeof Element !== 'undefined') {
  const elementProto = Element.prototype as unknown as Record<string, unknown>;
  if (typeof elementProto.getClientRects !== 'function') {
    elementProto.getClientRects = () => [] as unknown as DOMRectList;
  }
}

if (typeof window !== 'undefined' && typeof window.matchMedia !== 'function') {
  window.matchMedia = (query: string): MediaQueryList =>
    ({
      matches: false,
      media: query,
      onchange: null,
      addListener: () => undefined,
      removeListener: () => undefined,
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
      dispatchEvent: () => false,
    }) as MediaQueryList;
}
