/**
 * `notify()`: one call from a mail to the notifications, for code that sends or receives mail
 * itself (Astro API routes, Node servers, EmDash).
 */
import { type Config, parseConfig } from "./notifier.ts";
import { evaluate } from "./rules.ts";
import { type SendOptions, type SendResult, send } from "./send.ts";

/** A mail to forward. */
export interface Message {
	from: string;
	/** Every To and Cc address. */
	to?: string[];
	subject: string;
	/** Plain text. */
	body?: string;
	/** RFC 3339 text or a Date. Default: now. */
	date?: string | Date;
}

export interface NotifyResult {
	/** Names of the matched rules. */
	rules: string[];
	/** One entry per notifier, in the order the rules named them. */
	sent: Array<{ notifier: string; rule: string; result: SendResult }>;
}

/** Thrown by {@link notify} when the configuration has problems. */
export class ConfigError extends Error {
	constructor(readonly issues: string[]) {
		super(`invalid noroshi configuration: ${issues.join("; ")}`);
		this.name = "ConfigError";
	}
}

/**
 * Runs the rules of `config` on `message` and sends it to every notifier they name, all at the
 * same time, each once, so the whole call takes at most about one timeout. A failed send is
 * reported in the result, not thrown; an invalid `config` throws {@link ConfigError}.
 */
export async function notify(config: Config | unknown, message: Message, options: SendOptions = {}): Promise<NotifyResult> {
	const { notifiers, rules, issues } = parseConfig(config);
	if (issues.length > 0) throw new ConfigError(issues);

	const to = message.to ?? [];
	const decision = evaluate(rules, { from: message.from, to, subject: message.subject });
	const date = typeof message.date === "string" ? message.date : rfc3339(message.date ?? new Date());

	const sent = decision.notify.flatMap((name) => {
		const notifier = notifiers.get(name);
		if (notifier === undefined) return [];
		// The first matched rule that names this notifier.
		const rule = rules.find((r) => decision.rules.includes(r.name) && r.notify.includes(name))?.name ?? "";
		const notification = { title: message.subject, body: message.body ?? "", from: message.from, to, date, rule };
		return [send(notifier, notification, options).then((result) => ({ notifier: name, rule, result }))];
	});
	return { rules: decision.rules, sent: await Promise.all(sent) };
}

/** RFC 3339 in UTC, without fractions of a second. */
function rfc3339(date: Date): string {
	return date.toISOString().replace(/\.\d{3}Z$/, "Z");
}
