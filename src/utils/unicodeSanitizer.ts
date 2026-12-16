/**
 * UTF-16 surrogate pair safety utilities for Tauri v2 IPC (Rust serde_json).
 *
 * JavaScript's `String.prototype.slice()` operates on UTF-16 code units and can
 * split a 4-byte character (emoji / CJK Extension B) in half, leaving an unpaired
 * high surrogate (0xD800..0xDBFF) or low surrogate (0xDC00..0xDFFF).
 * `JSON.stringify()` emits that lone surrogate as `\ud8xx`, which Rust's
 * `serde_json` (used by Tauri v2 IPC) strictly rejects with:
 *   "unexpected end of hex escape at line 1 column ..."
 */

function isHighSurrogate(code: number): boolean {
  return code >= 0xd800 && code <= 0xdbff;
}

function isLowSurrogate(code: number): boolean {
  return code >= 0xdc00 && code <= 0xdfff;
}

/**
 * Replaces any unpaired UTF-16 surrogate code units with U+FFFD (same semantics
 * as ES2024 `String.prototype.toWellFormed()`, with a pure JS fallback).
 */
export function sanitizeLoneSurrogates(input: string): string {
  const str = String(input ?? '');
  if (!str) return str;

  const maybeWellFormed = str as string & { toWellFormed?: () => string };
  if (typeof maybeWellFormed.toWellFormed === 'function') {
    return maybeWellFormed.toWellFormed();
  }

  let out = '';
  for (let i = 0; i < str.length; i++) {
    const code = str.charCodeAt(i);
    if (isHighSurrogate(code)) {
      if (i + 1 < str.length && isLowSurrogate(str.charCodeAt(i + 1))) {
        out += str[i] + str[i + 1];
        i += 1;
      } else {
        out += '\uFFFD';
      }
    } else if (isLowSurrogate(code)) {
      out += '\uFFFD';
    } else {
      out += str[i];
    }
  }
  return out;
}

/**
 * Slices a string from the start without ever splitting a UTF-16 surrogate pair.
 */
export function safeSliceUnicode(input: string, maxUnits: number): string {
  const str = sanitizeLoneSurrogates(input);
  if (maxUnits <= 0) return '';
  if (str.length <= maxUnits) return str;
  let end = maxUnits;
  if (end > 0 && isHighSurrogate(str.charCodeAt(end - 1))) {
    end -= 1;
  }
  return str.slice(0, end);
}

/**
 * Slices the trailing `maxUnits` UTF-16 code units without splitting a surrogate pair.
 */
export function safeSliceTailUnicode(input: string, maxUnits: number): string {
  const str = sanitizeLoneSurrogates(input);
  if (maxUnits <= 0) return '';
  if (str.length <= maxUnits) return str;
  let start = str.length - maxUnits;
  if (start < str.length && isLowSurrogate(str.charCodeAt(start))) {
    start += 1;
  }
  return str.slice(start);
}

/**
 * Recursively sanitizes all strings inside a JSON-serializable payload before
 * sending across Tauri v2 IPC or HTTP JSON boundaries.
 */
export function sanitizeForIpc<T>(value: T): T {
  if (typeof value === 'string') {
    return sanitizeLoneSurrogates(value) as unknown as T;
  }
  if (Array.isArray(value)) {
    return value.map((item) => sanitizeForIpc(item)) as unknown as T;
  }
  if (value && typeof value === 'object') {
    const proto = Object.getPrototypeOf(value);
    if (proto !== Object.prototype && proto !== null) {
      return value;
    }
    const out: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(value as Record<string, unknown>)) {
      out[sanitizeLoneSurrogates(k)] = sanitizeForIpc(v);
    }
    return out as T;
  }
  return value;
}
