/**
 * The settings page's two lists as noroshi configuration (docs/config.md): webhooks are notifiers,
 * and each rule names the webhooks it sends to, as the WordPress plugin stores them. A notifier is
 * named after its URL, so a name never comes to mean another URL when webhooks are edited, reordered
 * or removed; what the page calls it is its `label`.
 */
import type { NotifierConfig, RuleConfig } from "@noroshi/core";

/** What the plugin keeps in `ctx.settings` under {@link SETTINGS_KEY}. */
export interface Stored {
	notifier: Array<NotifierConfig & { label?: string }>;
	rule: RuleConfig[];
}

/** A webhook of the form. */
export interface WebhookRow {
	/** What the form's rules call it. */
	key: string;
	label: string;
	url: string;
}

/**
 * A rule of the form: texts of which the subject must contain one, one per line (none: every mail), and
 * the keys of the webhooks to send to.
 */
export interface RuleRow {
	subject: string;
	notify: string[];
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
 * Builds the stored settings from the form: one stored rule per line of each rule. Every one has `continue`, so a mail reaches the webhooks
 * of all rules it matches and not only of the first. A URL given twice is kept once. `problems` says
 * what was left out and which rules send nothing; rows left blank are not worth a word.
 */
export async function build(webhooks: WebhookRow[], rules: RuleRow[]): Promise<{ stored: Stored; problems: string[] }> {
	const notifier: Stored["notifier"] = [];
	const nameOfKey = new Map<string, string>();
	const problems: string[] = [];
	for (const row of webhooks) {
		const url = row.url.trim();
		const label = row.label.trim();
		if (url === "") {
			if (label !== "") problems.push(`No webhook URL, left out: ${label}`);
			continue;
		}
		const type = typeOf(url);
		if (type === null) {
			problems.push(`Not a Slack or Discord webhook URL, left out: ${url}`);
			continue;
		}
		const name = await nameOf(type, url);
		nameOfKey.set(row.key, name);
		if (notifier.some((n) => n.name === name)) continue;
		notifier.push({ name, type, url, label: unusedLabel(label || type, notifier.map((n) => n.label)) });
	}

	const rule: RuleConfig[] = [];
	for (const row of rules) {
		const subjects = lines(row.subject);
		const notify = [...new Set(row.notify.flatMap((key) => nameOfKey.get(key) ?? []))];
		if (notify.length === 0) {
			if (subjects.length === 0) continue;
			problems.push(`No webhook chosen, so nothing is sent for: ${subjects.join(", ")}`);
		}
		if (subjects.length === 0) rule.push({ name: "all", notify, continue: true });
		for (const subject of subjects) rule.push({ name: subject, subject, notify, continue: true });
	}
	if (notifier.length > 0 && rule.length === 0) problems.push("There is no rule yet, so nothing is sent. Add one.");
	return { stored: { notifier, rule }, problems };
}

/** The stored webhooks, each with a label; 0.1.x stored none. */
export function webhooksOf(stored: Stored | null): Array<{ name: string; label: string; url: string }> {
	const out: Array<{ name: string; label: string; url: string }> = [];
	for (const n of stored?.notifier ?? []) {
		out.push({ name: n.name, label: unusedLabel(n.label || n.type, out.map((w) => w.label)), url: n.url });
	}
	return out;
}

/** The stored rules as the form shows them: neighbours that send to the same webhooks are one rule. */
export function rulesOf(stored: Stored | null): RuleRow[] {
	const out: RuleRow[] = [];
	for (const { subject = "", notify } of stored?.rule ?? []) {
		const last = out.at(-1);
		// A rule for every mail stays on its own, as it has no line to add
		if (last && (last.subject === "") === (subject === "") && [...last.notify].sort().join() === [...notify].sort().join()) {
			if (subject !== "") last.subject += `\n${subject}`;
		} else out.push({ subject, notify });
	}
	return out;
}

/** Non-empty trimmed lines, each once. */
function lines(text: string): string[] {
	const all = text.split(/\r?\n/).map((l) => l.trim());
	return [...new Set(all.filter((l) => l !== ""))];
}

/** The label, with a number after it when it is taken. */
function unusedLabel(label: string, used: Array<string | undefined>): string {
	let out = label;
	for (let i = 2; used.includes(out); i++) out = `${label}-${i}`;
	return out;
}
