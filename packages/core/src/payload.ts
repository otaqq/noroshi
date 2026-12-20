/**
 * Request bodies for each notifier type (docs/notifiers.md). They match the watcher's and the
 * WordPress plugin's byte for byte, which `fixtures/payloads/` checks.
 */
import type { NotifierType } from "./notifier.js";
import { clean, isBlank, trimEnd, truncate } from "./text.js";

/** One notification: a mail that a rule sent to a notifier. */
export interface Notification {
	/** The mail's subject. */
	title: string;
	/** The mail's body, as plain text. */
	body: string;
	from: string;
	to: string[];
	/** RFC 3339. Absent when the mail has no valid date. */
	date?: string;
	/** The rule that sent it. */
	rule: string;
	/** Watcher only. */
	mailbox?: string;
}

const NO_SUBJECT = "(no subject)";

/** The JSON body to send to a notifier of `type`. */
export function payload(type: NotifierType, notification: Notification): Record<string, unknown> {
	const n = cleaned(notification);
	switch (type) {
		case "slack":
			return slack(n);
		case "discord":
			return discord(n);
		case "webhook":
			return webhook(n);
	}
}

function cleaned(n: Notification): Notification {
	return {
		title: clean(n.title),
		body: clean(n.body),
		from: clean(n.from),
		to: n.to.map(clean),
		rule: clean(n.rule),
		...(n.date === undefined ? {} : { date: n.date }),
		...(n.mailbox === undefined ? {} : { mailbox: n.mailbox }),
	};
}

function title(n: Notification): string {
	return isBlank(n.title) ? NO_SUBJECT : n.title;
}

function meta(n: Notification): Array<[string, string]> {
	const out: Array<[string, string]> = [];
	if (n.from !== "") out.push(["From", n.from]);
	if (n.to.length > 0) out.push(["To", n.to.join(", ")]);
	if (n.date !== undefined) out.push(["Date", n.date]);
	if (n.rule !== "") out.push(["Rule", n.rule]);
	if (n.mailbox !== undefined) out.push(["Mailbox", n.mailbox]);
	return out;
}

function slack(n: Notification): Record<string, unknown> {
	const plain = (text: string) => ({ type: "plain_text", text, emoji: false });
	const blocks: unknown[] = [{ type: "header", text: plain(truncate(title(n), 150)) }];
	if (!isBlank(n.body)) {
		// rich_text, not a section's plain_text: Slack's clients fold the line breaks of plain_text. Its `text`
		// element is shown as typed too, without markup or mentions.
		const body = { type: "text", text: truncate(trimEnd(n.body), 3000) };
		blocks.push({ type: "rich_text", elements: [{ type: "rich_text_section", elements: [body] }] });
	}
	const m = meta(n).map(([name, value]) => `${name}: ${value}`);
	if (m.length > 0) blocks.push({ type: "context", elements: [plain(truncate(m.join("  |  "), 2000))] });
	// `text` is the fallback for notifications; Slack parses it as mrkdwn, so escape it.
	const text = truncate(title(n), 3000).replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
	return { text, blocks };
}

function discord(n: Notification): Record<string, unknown> {
	const t = truncate(title(n), 256);
	const fields: unknown[] = [];
	let used = t.length;
	for (const [name, full] of meta(n)) {
		if (name === "Date") continue;
		const value = truncate(full, 1024);
		used += name.length + value.length;
		fields.push({ name, value, inline: false });
	}
	const description = truncate(trimEnd(n.body), Math.min(4096, Math.max(0, 6000 - used)));

	const embed: Record<string, unknown> = { title: t, fields };
	if (!isBlank(description)) embed.description = description;
	if (n.date !== undefined) embed.timestamp = n.date;
	// Never ping anyone because a mail happened to contain @everyone or <@id>.
	return { allowed_mentions: { parse: [] }, embeds: [embed] };
}

function webhook(n: Notification): Record<string, unknown> {
	return {
		source: "noroshi",
		rule: n.rule,
		title: n.title,
		body: n.body,
		from: n.from,
		to: n.to,
		...(n.mailbox === undefined ? {} : { mailbox: n.mailbox }),
		...(n.date === undefined ? {} : { date: n.date }),
	};
}
