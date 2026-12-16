/**
 * The settings page's two fields as noroshi configuration (docs/config.md): one notifier per
 * webhook URL, one rule per subject word, as the WordPress plugin stores them. A notifier is named
 * after its URL, so a name never comes to mean another URL when URLs are reordered or removed.
 */
import type { NotifierConfig, RuleConfig } from "@noroshi/core";

/** What the plugin keeps in `ctx.settings` under {@link SETTINGS_KEY}. */
export interface Stored {
	notifier: NotifierConfig[];
	rule: RuleConfig[];
	/** The words as typed, to show them again. */
	words: string[];
}

export const SETTINGS_KEY = "config";

/** Hosts the manifest's `allowedHosts` lets the plugin reach. */
const DISCORD_HOSTS = ["discord.com", "discordapp.com"];

/** The notifier type of a webhook URL, or null when it is neither a Slack nor a Discord webhook. */
export function typeOf(url: string): "slack" | "discord" | null {
	let u: URL;
	try {
		u = new URL(url);
	} catch {
		return null;
	}
	if (u.protocol !== "https:") return null;
	if (u.hostname === "hooks.slack.com") return "slack";
	if (DISCORD_HOSTS.includes(u.hostname) && u.pathname.startsWith("/api/webhooks/")) return "discord";
	return null;
}

/** The notifier name for a webhook URL: its type and the first 12 hex digits of the URL's SHA-256. */
export async function nameOf(type: string, url: string): Promise<string> {
	const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(url)));
	const hex = Array.from(digest.subarray(0, 6), (b) => b.toString(16).padStart(2, "0")).join("");
	return `${type}-${hex}`;
}

/**
 * Builds the stored settings from the form. Lines are trimmed and blank ones skipped; a URL given
 * twice is kept once; URLs that are not Slack or Discord webhooks are left out and returned in
 * `leftOut`.
 */
export async function build(urls: string, words: string): Promise<{ stored: Stored; leftOut: string[] }> {
	const notifier: NotifierConfig[] = [];
	const leftOut: string[] = [];
	for (const url of lines(urls)) {
		const type = typeOf(url);
		if (type === null) {
			leftOut.push(url);
			continue;
		}
		const name = await nameOf(type, url);
		if (!notifier.some((n) => n.name === name)) notifier.push({ name, type, url });
	}

	const wordList = lines(words);
	const names = notifier.map((n) => n.name);
	let rule: RuleConfig[] = [];
	if (names.length > 0) {
		rule = wordList.length > 0 ? wordList.map((w) => ({ name: w, subject: w, notify: names })) : [{ name: "all", notify: names }];
	}
	return { stored: { notifier, rule, words: wordList }, leftOut };
}

function lines(text: string): string[] {
	return text
		.split(/\r?\n/)
		.map((l) => l.trim())
		.filter((l) => l !== "");
}
