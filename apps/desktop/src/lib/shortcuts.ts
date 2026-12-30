// Keyboard-first shortcut registry (`docs/DESIGN_SYSTEM.md §5`).

export type ShortcutAction =
  | 'quickSearch'
  | 'fullSearch'
  | 'newNote'
  | 'forceSave'
  | 'createCheckpoint'
  | 'toggleEditRead'
  | 'toggleSplit'
  | 'toggleSidebar'
  | 'toggleInspector'
  | 'bold'
  | 'italic'
  | 'inlineCode'
  | 'insertLink'
  | 'insertMathBlock'
  | 'exportDialog'
  | 'readingPreferences'
  | 'zoomIn'
  | 'zoomOut'
  | 'zoomReset';

export type ShortcutScope = 'global' | 'editor' | 'outside-editor';

export interface KeyCombo {
  key: string;
  /** Cmd on macOS, Ctrl on Windows/Linux. */
  primary?: boolean;
  shift?: boolean;
  alt?: boolean;
}

export interface ShortcutBinding {
  combo: KeyCombo;
  platform: 'all' | 'mac' | 'other';
  scope: ShortcutScope;
}

export interface ShortcutDefinition {
  action: ShortcutAction;
  label: string;
  bindings: ShortcutBinding[];
}

const primary = (key: string, extra: Omit<KeyCombo, 'key' | 'primary'> = {}): KeyCombo => ({
  key,
  primary: true,
  ...extra,
});

export const SHORTCUT_DEFINITIONS: ShortcutDefinition[] = [
  {
    action: 'quickSearch',
    label: 'Quick Search / Open Note',
    bindings: [{ combo: primary('k'), platform: 'all', scope: 'global' }],
  },
  {
    action: 'fullSearch',
    label: 'Project-Wide Full Search',
    bindings: [{ combo: primary('f', { shift: true }), platform: 'all', scope: 'global' }],
  },
  {
    action: 'newNote',
    label: 'New Note',
    bindings: [{ combo: primary('n'), platform: 'all', scope: 'global' }],
  },
  {
    action: 'forceSave',
    label: 'Force Save Now',
    bindings: [{ combo: primary('s'), platform: 'all', scope: 'global' }],
  },
  {
    action: 'createCheckpoint',
    label: 'Create Named Checkpoint',
    bindings: [{ combo: primary('s', { shift: true }), platform: 'all', scope: 'global' }],
  },
  {
    action: 'toggleEditRead',
    label: 'Toggle Edit / Read Mode',
    bindings: [{ combo: primary('e'), platform: 'all', scope: 'global' }],
  },
  {
    action: 'toggleSplit',
    label: 'Toggle Split View',
    bindings: [{ combo: primary('\\'), platform: 'all', scope: 'global' }],
  },
  {
    action: 'toggleSidebar',
    label: 'Toggle Left Sidebar',
    bindings: [
      { combo: primary('l', { shift: true }), platform: 'all', scope: 'global' },
      { combo: primary('b'), platform: 'mac', scope: 'outside-editor' },
    ],
  },
  {
    action: 'toggleInspector',
    label: 'Toggle Right Inspector',
    bindings: [{ combo: primary('i', { shift: true }), platform: 'all', scope: 'global' }],
  },
  {
    action: 'bold',
    label: 'Bold',
    bindings: [{ combo: primary('b'), platform: 'all', scope: 'editor' }],
  },
  {
    action: 'italic',
    label: 'Italic',
    bindings: [{ combo: primary('i'), platform: 'all', scope: 'editor' }],
  },
  {
    action: 'inlineCode',
    label: 'Inline Code',
    bindings: [{ combo: primary('`'), platform: 'all', scope: 'editor' }],
  },
  {
    action: 'insertLink',
    label: 'Insert Link',
    bindings: [{ combo: primary('k', { shift: true }), platform: 'all', scope: 'editor' }],
  },
  {
    action: 'insertMathBlock',
    label: 'Insert Math Block',
    bindings: [{ combo: primary('m', { shift: true }), platform: 'all', scope: 'editor' }],
  },
  {
    action: 'exportDialog',
    label: 'Export Dialog',
    bindings: [{ combo: primary('e', { shift: true }), platform: 'all', scope: 'global' }],
  },
  {
    action: 'readingPreferences',
    label: 'Reading Preferences',
    bindings: [{ combo: primary(','), platform: 'all', scope: 'global' }],
  },
  {
    action: 'zoomIn',
    label: 'Zoom In',
    bindings: [
      { combo: primary('='), platform: 'all', scope: 'global' },
      // `+` is unshifted on Spanish and other layouts, and on the numpad.
      { combo: primary('+'), platform: 'all', scope: 'global' },
      { combo: primary('+', { shift: true }), platform: 'all', scope: 'global' },
    ],
  },
  {
    action: 'zoomOut',
    label: 'Zoom Out',
    bindings: [{ combo: primary('-'), platform: 'all', scope: 'global' }],
  },
  {
    action: 'zoomReset',
    label: 'Reset Zoom',
    bindings: [{ combo: primary('0'), platform: 'all', scope: 'global' }],
  },
];

export function isMacPlatform(): boolean {
  if (typeof navigator === 'undefined') return false;
  const platform = navigator.platform || '';
  const userAgent = navigator.userAgent || '';
  return /Mac|iPhone|iPad|iPod/i.test(platform) || /Mac OS X/i.test(userAgent);
}

function normalizeKey(key: string): string {
  if (key === ' ') return 'space';
  return key.length === 1 ? key.toLowerCase() : key.toLowerCase();
}

export function matchesCombo(event: KeyboardEvent, combo: KeyCombo, isMac: boolean): boolean {
  const primaryPressed = isMac ? event.metaKey : event.ctrlKey;
  const wrongPrimary = isMac ? event.ctrlKey : event.metaKey;
  if (Boolean(combo.primary) !== primaryPressed) return false;
  if (wrongPrimary) return false;
  if (Boolean(combo.shift) !== event.shiftKey) return false;
  if (Boolean(combo.alt) !== event.altKey) return false;
  return normalizeKey(event.key) === normalizeKey(combo.key);
}

export function getBindingsForAction(action: ShortcutAction): ShortcutBinding[] {
  return SHORTCUT_DEFINITIONS.find((def) => def.action === action)?.bindings ?? [];
}

export function matchesShortcut(
  event: KeyboardEvent,
  action: ShortcutAction,
  isMac: boolean = isMacPlatform(),
): boolean {
  const bindings = getBindingsForAction(action);
  return bindings.some((binding) => {
    if (binding.platform === 'mac' && !isMac) return false;
    if (binding.platform === 'other' && isMac) return false;
    return matchesCombo(event, binding.combo, isMac);
  });
}

/** Returns the action + scope matching a keyboard event, if any. */
export function resolveShortcut(
  event: KeyboardEvent,
  isMac: boolean = isMacPlatform(),
): { action: ShortcutAction; scope: ShortcutScope } | null {
  for (const def of SHORTCUT_DEFINITIONS) {
    for (const binding of def.bindings) {
      if (binding.platform === 'mac' && !isMac) continue;
      if (binding.platform === 'other' && isMac) continue;
      if (matchesCombo(event, binding.combo, isMac)) {
        return { action: def.action, scope: binding.scope };
      }
    }
  }
  return null;
}

export function formatShortcut(action: ShortcutAction, isMac: boolean = isMacPlatform()): string {
  const bindings = getBindingsForAction(action).filter(
    (binding) => binding.platform === 'all' || (binding.platform === 'mac') === isMac,
  );
  const binding = bindings[0];
  if (!binding) return '';
  const parts: string[] = [];
  if (binding.combo.primary) parts.push(isMac ? '⌘' : 'Ctrl');
  if (binding.combo.shift) parts.push(isMac ? '⇧' : 'Shift');
  if (binding.combo.alt) parts.push(isMac ? '⌥' : 'Alt');
  const key = binding.combo.key === ' ' ? 'Space' : binding.combo.key.toUpperCase();
  parts.push(key);
  return parts.join(isMac ? '' : '+');
}

export type ShortcutHandler = (event: KeyboardEvent) => void;

/**
 * Registry that dispatches global keyboard events to action handlers.
 * Editor-scoped actions are left to CodeMirror's own keymap.
 */
export class ShortcutRegistry {
  private handlers = new Map<ShortcutAction, ShortcutHandler>();
  private isMac: boolean;

  constructor(isMac: boolean = isMacPlatform()) {
    this.isMac = isMac;
  }

  register(action: ShortcutAction, handler: ShortcutHandler): () => void {
    this.handlers.set(action, handler);
    return () => {
      if (this.handlers.get(action) === handler) this.handlers.delete(action);
    };
  }

  handleKeyDown(event: KeyboardEvent): boolean {
    if (event.defaultPrevented) return false;
    const target = event.target as HTMLElement | null;
    const inEditor = Boolean(target?.closest?.('.cm-editor'));
    const resolved = resolveShortcut(event, this.isMac);
    if (!resolved) return false;
    const { action, scope } = resolved;
    if (scope === 'editor' && !inEditor) return false;
    if (scope === 'outside-editor' && inEditor) return false;
    // Global shortcuts should not fire while typing into plain form inputs,
    // except save, search and interface zoom.
    const inInput =
      target?.tagName === 'INPUT' || target?.tagName === 'TEXTAREA' || target?.tagName === 'SELECT';
    if (
      inInput &&
      action !== 'forceSave' &&
      action !== 'quickSearch' &&
      action !== 'fullSearch' &&
      action !== 'createCheckpoint' &&
      action !== 'zoomIn' &&
      action !== 'zoomOut' &&
      action !== 'zoomReset'
    ) {
      return false;
    }
    const handler = this.handlers.get(action);
    if (!handler) return false;
    event.preventDefault();
    handler(event);
    return true;
  }

  attach(target: Window | Document = window): () => void {
    const listener = (event: KeyboardEvent) => {
      this.handleKeyDown(event);
    };
    target.addEventListener('keydown', listener as EventListener);
    return () => target.removeEventListener('keydown', listener as EventListener);
  }
}
