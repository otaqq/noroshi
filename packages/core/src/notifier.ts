/**
 * Notifiers: where notifications go (docs/config.md, `notifier`), and reading a whole
 * configuration.
 */
import { isObject, Rule, type RuleConfig } from "./rules.ts";

/** The notifier types @noroshi/core can send to. */
export const PAYLOAD_TYPES = ["slack", "discord", "webhook"] as const;

export type NotifierType = (typeof PAYLOAD_TYPES)[number];

const KNOWN_TYPES = ["slack", "discord", "teams", "google-chat", "telegram", "webhook"];

/** A notifier as written in the configuration. */
export interface NotifierConfig {
	name: string;
	type: NotifierType;
	url: string;
	/** `webhook` only: extra HTTP headers. */
	headers?: Record<string, string>;
}

/** A checked notifier. */
export interface Notifier {
	name: string;
	type: NotifierType;
	url: string;
	headers: Record<string, string>;
}

/** The `notifier` and `rule` lists of the configuration; the watcher's other sections are ignored. */
export interface Config {
	notifier?: NotifierConfig[];
	rule?: RuleConfig[];
}

/** A checked configuration. */
export interface ParsedConfig {
	notifiers: Map<string, Notifier>;
	rules: Rule[];
	/** Every problem found; the entries they are about are left out. */
	issues: string[];
}

/**
 * Checks one notifier of the configuration. Every problem is added to `issues`; a notifier with any
 * problem is not returned.
 */
export function parseNotifier(config: unknown, issues: string[]): Notifier | null {
	const c = isObject(config) ? config : {};
	if (typeof c.name !== "string" || c.name === "") {
		issues.push("notifier: `name` is required");
		return null;
	}
	const ctx = `notifier "${c.name}"`;
	const type = c.type;
	if (typeof type !== "string" || !KNOWN_TYPES.includes(type)) {
		issues.push(`${ctx}: unknown type "${typeof type === "string" || typeof type === "number" ? type : ""}"`);
		return null;
	}
	if (!isPayloadType(type)) {
		issues.push(`${ctx}: type "${type}" is not available in @noroshi/core yet (${PAYLOAD_TYPES.join(", ")})`);
		return null;
	}
	const before = issues.length;

	const url = typeof c.url === "string" && isHttpUrl(c.url) ? c.url : null;
	if (url === null) issues.push(`${ctx}: \`url\` must be an http or https URL`);

	const headers: Record<string, string> = {};
	const given = c.headers ?? {};
	if (isObject(given) && Object.keys(given).length > 0 && type !== "webhook") {
		issues.push(`${ctx}: \`headers\` is for webhook only`);
	} else if (isObject(given) && Object.values(given).every((v) => typeof v === "string")) {
		Object.assign(headers, given);
	} else {
		issues.push(`${ctx}: \`headers\` must map header names to strings`);
	}

	if (issues.length !== before || url === null) return null;
	return { name: c.name, type, url, headers };
}

/**
 * Checks a whole configuration: notifiers by name, rules in order. Invalid entries, and rules that
 * name a notifier that is not there, are left out and reported in `issues`.
 */
export function parseConfig(config: unknown): ParsedConfig {
	const out: ParsedConfig = { notifiers: new Map(), rules: [], issues: [] };
	if (!isObject(config)) return out;
	for (const entry of entries(config, "notifier", out.issues)) {
		const n = parseNotifier(entry, out.issues);
		if (n !== null) out.notifiers.set(n.name, n);
	}
	for (const entry of entries(config, "rule", out.issues)) {
		const rule = Rule.parse(entry, out.issues);
		if (rule === null) continue;
		const unknown = rule.notify.filter((n) => !out.notifiers.has(n));
		for (const n of unknown) out.issues.push(`rule "${rule.name}": unknown notifier "${n}"`);
		if (unknown.length === 0) out.rules.push(rule);
	}
	return out;
}

/** The objects of the list `key`, in order; anything else in it is reported. */
function* entries(config: Record<string, unknown>, key: string, issues: string[]): Generator<Record<string, unknown>> {
	const list = config[key];
	if (!Array.isArray(list)) return;
	for (const entry of list) {
		if (isObject(entry)) yield entry;
		else issues.push(`${key}: each entry must be an object`);
	}
}

function isPayloadType(type: string): type is NotifierType {
	return (PAYLOAD_TYPES as readonly string[]).includes(type);
}

function isHttpUrl(text: string): boolean {
	if (!/^https?:\/\//i.test(text)) return false;
	try {
		return new URL(text).host !== "";
	} catch {
		return false;
	}
}
