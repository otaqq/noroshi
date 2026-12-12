/**
 * Rules: which mail goes to which notifiers (docs/config.md, `rule`).
 */

/** A rule as written in the configuration. */
export interface RuleConfig {
	name: string;
	mailbox?: string;
	from?: string;
	to?: string;
	subject?: string;
	subject_regex?: string;
	notify: string[];
	continue?: boolean;
	delete?: "trash" | "expunge";
}

/** What the rules look at in a mail. */
export interface Mail {
	from: string;
	/** Every To and Cc address. */
	to: string[];
	subject: string;
	/** Watcher only; a rule with `mailbox` never matches a mail without one. */
	mailbox?: string;
}

/** What the rules decided for one mail. */
export interface Decision {
	/** Names of the matched rules, in order. */
	rules: string[];
	/** Notifiers to send to, without duplicates, in first-seen order. */
	notify: string[];
	/** Watcher only. "expunge" wins over "trash". */
	delete: "trash" | "expunge" | null;
}

/** A checked rule. */
export class Rule {
	private constructor(
		readonly name: string,
		readonly notify: readonly string[],
		readonly continues: boolean,
		readonly deletes: "trash" | "expunge" | null,
		private readonly mailbox: string | null,
		private readonly from: string | null,
		private readonly to: string | null,
		private readonly subject: string | null,
		private readonly subjectRegex: RegExp | null,
	) {}

	/**
	 * Checks one rule of the configuration. Every problem is added to `issues`; a rule with any
	 * problem is not returned.
	 */
	static parse(config: unknown, issues: string[]): Rule | null {
		const c = isObject(config) ? config : {};
		if (typeof c.name !== "string" || c.name === "") {
			issues.push("rule: `name` is required");
			return null;
		}
		const ctx = `rule "${c.name}"`;
		const before = issues.length;

		const notify = c.notify;
		const names = Array.isArray(notify) && notify.every((n) => typeof n === "string") ? (notify as string[]) : null;
		if (names === null) issues.push(`${ctx}: \`notify\` must be a list of notifier names`);

		const mailbox = optionalString(c, "mailbox", ctx, issues);
		const from = condition(c, "from", ctx, issues);
		const to = condition(c, "to", ctx, issues);
		const subject = condition(c, "subject", ctx, issues);

		let subjectRegex: RegExp | null = null;
		const pattern = optionalString(c, "subject_regex", ctx, issues);
		if (pattern !== null) {
			subjectRegex = toRegExp(pattern);
			if (subjectRegex === null) issues.push(`${ctx}: \`subject_regex\` is not a valid regex`);
		}

		const given = c.delete ?? null;
		const del = given === "trash" || given === "expunge" ? given : null;
		if (given !== null && del === null) issues.push(`${ctx}: \`delete\` must be "trash" or "expunge"`);

		if (issues.length !== before) return null;
		return new Rule(c.name, names ?? [], c.continue === true, del, mailbox, from, to, subject, subjectRegex);
	}

	/** Whether every condition of the rule holds for `mail`. A rule without conditions matches all. */
	matches(mail: Mail): boolean {
		if (this.mailbox !== null && mail.mailbox !== this.mailbox) return false;
		if (this.from !== null && !contains(mail.from, this.from)) return false;
		const to = this.to;
		if (to !== null && !mail.to.some((address) => contains(address, to))) return false;
		if (this.subjectRegex !== null) return this.subjectRegex.test(mail.subject);
		if (this.subject !== null) return contains(mail.subject, this.subject);
		return true;
	}
}

/** {@link Rule.parse} as a function. */
export function parseRule(config: unknown, issues: string[]): Rule | null {
	return Rule.parse(config, issues);
}

/**
 * Runs the rules in order: the first match wins unless it sets `continue`; the results of continued
 * matches are merged. No match: nothing to notify.
 */
export function evaluate(rules: readonly Rule[], mail: Mail): Decision {
	const decision: Decision = { rules: [], notify: [], delete: null };
	for (const rule of rules) {
		if (!rule.matches(mail)) continue;
		decision.rules.push(rule.name);
		for (const n of rule.notify) if (!decision.notify.includes(n)) decision.notify.push(n);
		if (rule.deletes !== null && decision.delete !== "expunge") decision.delete = rule.deletes;
		if (!rule.continues) break;
	}
	return decision;
}

/**
 * Turns a pattern written for Rust's `regex` and PCRE into a RegExp, or null when it is not valid.
 * JavaScript has no `(?i)`-style flags, so those at the very start become RegExp flags; elsewhere
 * they are invalid. The `u` flag makes `.` match characters, not UTF-16 units.
 */
function toRegExp(pattern: string): RegExp | null {
	const lead = /^\(\?([ims]+)\)/.exec(pattern);
	const flags = lead ? [...new Set(lead[1])].join("") : "";
	try {
		return new RegExp(lead ? pattern.slice(lead[0].length) : pattern, `u${flags}`);
	} catch {
		return null;
	}
}

function condition(c: Record<string, unknown>, field: string, ctx: string, issues: string[]): string | null {
	const value = optionalString(c, field, ctx, issues);
	if (value === "") issues.push(`${ctx}: \`${field}\` is empty (it would match everything; remove it instead)`);
	return value === null ? null : value.toLowerCase();
}

function optionalString(c: Record<string, unknown>, field: string, ctx: string, issues: string[]): string | null {
	const value = c[field] ?? null;
	if (value === null || typeof value === "string") return value;
	issues.push(`${ctx}: \`${field}\` must be a string`);
	return null;
}

function contains(haystack: string, lowerNeedle: string): boolean {
	return haystack.toLowerCase().includes(lowerNeedle);
}

/** Whether `v` is a plain object (not null, not an array). */
export function isObject(v: unknown): v is Record<string, unknown> {
	return typeof v === "object" && v !== null && !Array.isArray(v);
}
