export type ModifierName = "Ctrl" | "Alt" | "Shift" | "Win";

type ModifierEventFlag = "ctrlKey" | "altKey" | "shiftKey" | "metaKey";
type CanonicalModifier = "control" | "alt" | "shift" | "super";

interface ModifierSpec {
  readonly label: ModifierName;
  readonly canonical: CanonicalModifier;
  readonly flag: ModifierEventFlag;
  readonly codes: readonly [string, string];
  readonly aliases: readonly string[];
}

const MODIFIER_SPECS: readonly ModifierSpec[] = [
  {
    label: "Ctrl",
    canonical: "control",
    flag: "ctrlKey",
    codes: ["ControlLeft", "ControlRight"],
    aliases: ["ctrl", "control"],
  },
  {
    label: "Alt",
    canonical: "alt",
    flag: "altKey",
    codes: ["AltLeft", "AltRight"],
    aliases: ["alt", "option"],
  },
  {
    label: "Shift",
    canonical: "shift",
    flag: "shiftKey",
    codes: ["ShiftLeft", "ShiftRight"],
    aliases: ["shift"],
  },
  {
    label: "Win",
    canonical: "super",
    flag: "metaKey",
    codes: ["MetaLeft", "MetaRight"],
    aliases: ["super", "win", "meta", "cmd"],
  },
];

const MODIFIER_CODES = new Set<string>(MODIFIER_SPECS.flatMap((spec) => spec.codes));
const MODIFIER_ORDER: readonly CanonicalModifier[] = MODIFIER_SPECS.map((spec) => spec.canonical);

// Keep token names aligned with `normalize_shortcut_token` in `src-tauri/src/hotkey.rs`.
const SPECIAL_CODE_MAP: Record<string, string> = {
  Space: "Space",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  PageUp: "PageUp",
  PageDown: "PageDown",
  Home: "Home",
  End: "End",
  Insert: "Insert",
  Delete: "Delete",
  Tab: "Tab",
  Enter: "Enter",
  Backspace: "Backspace",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
  Backquote: "`",
  NumpadAdd: "NumpadAdd",
  NumpadSubtract: "NumpadSubtract",
  NumpadMultiply: "NumpadMultiply",
  NumpadDivide: "NumpadDivide",
  NumpadDecimal: "NumpadDecimal",
  NumpadEnter: "NumpadEnter",
  NumpadEqual: "NumpadEqual",
};

const NAVIGATION_KEYS = new Set([
  "Up",
  "Down",
  "Left",
  "Right",
  "PageUp",
  "PageDown",
  "Home",
  "End",
  "Insert",
  "Delete",
]);

const FUNCTION_KEY_PATTERN = /^F([1-9]|1[0-9]|2[0-4])$/;

type KeyEventSnapshot = Pick<
  KeyboardEvent,
  "ctrlKey" | "altKey" | "shiftKey" | "metaKey" | "code" | "type"
>;

export type HotkeyCaptureResult =
  | { kind: "cancel" }
  | { kind: "clear" }
  | { kind: "modifier-only"; modifiers: ModifierName[] }
  | { kind: "invalid"; reason: string }
  | { kind: "captured"; shortcut: string };

/** Returns held Windows modifiers in canonical display order (`Ctrl`, `Alt`, `Shift`, `Win`). */
export function getHeldModifiers(e: KeyEventSnapshot): ModifierName[] {
  const isDown = e.type === "keydown";
  const isUp = e.type === "keyup";
  const modifiers: ModifierName[] = [];

  for (const spec of MODIFIER_SPECS) {
    const matchesCode = spec.codes.includes(e.code);
    const held = (e[spec.flag] || (isDown && matchesCode)) && !(isUp && matchesCode);
    if (held) {
      modifiers.push(spec.label);
    }
  }

  return modifiers;
}

/** Maps physical W3C `KeyboardEvent.code` values to layout-independent Clair shortcut tokens. */
function mapEventCodeToKeyToken(code: string): string | null {
  if (/^Key[A-Z]$/.test(code)) {
    return code.slice(3);
  }
  if (/^Digit[0-9]$/.test(code)) {
    return code.slice(5);
  }
  if (FUNCTION_KEY_PATTERN.test(code)) {
    return code;
  }
  if (/^Numpad[0-9]$/.test(code)) {
    return code;
  }
  return SPECIAL_CODE_MAP[code] ?? null;
}

/** Interprets a `keydown` event while recording a global keyboard shortcut. */
export function captureShortcutFromKeyEvent(e: KeyEventSnapshot): HotkeyCaptureResult {
  const modifiers = getHeldModifiers(e);

  if (MODIFIER_CODES.has(e.code)) {
    return { kind: "modifier-only", modifiers };
  }

  if (e.code === "Escape" && modifiers.length === 0) {
    return { kind: "cancel" };
  }

  if ((e.code === "Backspace" || e.code === "Delete") && modifiers.length === 0) {
    return { kind: "clear" };
  }

  const keyToken = mapEventCodeToKeyToken(e.code);
  if (!keyToken) {
    return { kind: "invalid", reason: "That key cannot be used as a global shortcut." };
  }

  const isFunctionKey = FUNCTION_KEY_PATTERN.test(keyToken);
  const isNavigationKey = NAVIGATION_KEYS.has(keyToken);
  const hasPrimaryModifier = modifiers.some((m) => m === "Ctrl" || m === "Alt" || m === "Win");

  if (!isFunctionKey) {
    if (isNavigationKey) {
      if (modifiers.length === 0) {
        return { kind: "invalid", reason: "Add Ctrl, Alt, Shift, or Win with this key." };
      }
    } else if (!hasPrimaryModifier) {
      return { kind: "invalid", reason: "Include Ctrl, Alt, or Win with this key." };
    }
  }

  return {
    kind: "captured",
    shortcut: [...modifiers, keyToken].join("+"),
  };
}

/** Splits a stored shortcut string into displayable keycap tokens. */
export function splitShortcutTokens(shortcut: string): string[] {
  return shortcut
    .split("+")
    .map((part) => part.trim())
    .filter(Boolean);
}

const CANONICAL_TOKEN_MAP: Record<string, string> = {
  ...Object.fromEntries(
    MODIFIER_SPECS.flatMap((spec) => spec.aliases.map((alias) => [alias, spec.canonical])),
  ),
  ...Object.fromEntries(
    Object.entries(SPECIAL_CODE_MAP).map(([code, token]) => [
      token.toLowerCase(),
      code.toLowerCase(),
    ]),
  ),
  spacebar: "space",
  del: "delete",
  return: "enter",
  esc: "escape",
};

/** Produces a canonical comparison key to detect duplicate Lookup and Screen OCR shortcuts. */
export function normalizeShortcutKey(shortcut: string): string {
  const parts = splitShortcutTokens(shortcut).map((part) => {
    const lower = part.toLowerCase();
    return CANONICAL_TOKEN_MAP[lower] ?? lower;
  });
  if (parts.length === 0) return "";

  const mods = new Set<CanonicalModifier>();
  const keys: string[] = [];
  for (const part of parts) {
    if ((MODIFIER_ORDER as readonly string[]).includes(part)) {
      mods.add(part as CanonicalModifier);
    } else {
      keys.push(part);
    }
  }

  const orderedMods = MODIFIER_ORDER.filter((m) => mods.has(m));
  return [...orderedMods, ...keys].join("+");
}
