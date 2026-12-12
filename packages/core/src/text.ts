/**
 * Text helpers shared by the payloads and the sender. Lengths are UTF-16 code units, which is what
 * the vendors' limits are checked against (docs/notifiers.md).
 */

/** Replaces lone surrogates with U+FFFD, so that the text always encodes as UTF-8. */
export function clean(text: string): string {
	return text.toWellFormed();
}

/**
 * Cuts `text` to at most `max` UTF-16 units, ending a cut text with "…". Never splits a surrogate
 * pair.
 */
export function truncate(text: string, max: number): string {
	if (text.length <= max) return text;
	if (max <= 0) return "";
	let out = "";
	for (const char of text) {
		if (out.length + char.length > max - 1) break;
		out += char;
	}
	return `${out}…`;
}

/** Removes trailing whitespace: Unicode White_Space, as Rust's `trim_end` does. */
export function trimEnd(text: string): string {
	return text.replace(/\p{White_Space}+$/u, "");
}

/** Whether `text` is empty or only whitespace. */
export function isBlank(text: string): boolean {
	return trimEnd(text) === "";
}
