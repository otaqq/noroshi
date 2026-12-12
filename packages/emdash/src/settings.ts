/**
 * The settings page's two fields as noroshi configuration (docs/config.md): one notifier per
 * webhook URL, one rule per subject word, as the WordPress plugin stores them.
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

/**
 * Builds the stored settings from the form. Lines are trimmed and blank ones skipped; URLs that are
 * not Slack or Discord webhooks are left out and returned in `leftOut`.
 */
export function build(urls: string, words: string): { stored: Stored; leftOut: string[] } {
	const notifier: NotifierConfig[] = [];
	const leftOut: string[] = [];
	for (const url of lines(urls)) {
		const type = typeOf(url);
		if (type === null) leftOut.push(url);
		else notifier.push({ name: `${type}-${notifier.length + 1}`, type, url });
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
