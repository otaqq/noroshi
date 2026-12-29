/**
 * noroshi-emdash: forwards the mail the site sends (`email:afterSend`) to Slack and Discord when its
 * subject matches a rule, through @noroshi/core. The settings page takes the webhooks and the rules,
 * each with the webhooks it sends to, and sends a test notification.
 *
 * EmDash's own system mail (magic links, invites) goes straight to the email transport and never
 * reaches `email:afterSend`, so it is not forwarded (docs/design.md, "EmDash notes").
 */
import { ConfigError, notify, parseConfig, send } from "@noroshi/core";
import type { PluginContext, SandboxedPlugin } from "emdash/plugin";
import { build, type RuleRow, rulesOf, SETTINGS_KEY, type Stored, type WebhookRow, webhooksOf } from "./settings.ts";

/**
 * EmDash stops an after-hook at 5 s; the notifiers are sent to at the same time, each with this
 * timeout, so they finish before that.
 */
const TIMEOUT_MS = 4000;

/** More rows of a kind than anyone needs; keeps a made-up request from asking for an endless page. */
const MAX_ROWS = 200;

type Notice = { ok: boolean; message: string };

/** The rows of one list on the page: how many were given out so far, and which are removed again. */
interface Rows {
	/** Removed ones included, so that a row's number is never used again. */
	count: number;
	removed: number[];
}

/**
 * What + and − changed on the page since it was loaded or saved; nothing is stored until Save. The
 * buttons carry it, since the plugin keeps no state between requests.
 */
interface Draft {
	/** The form's id. The admin keeps what was typed for as long as it stays the same. */
	form: string;
	webhooks: Rows;
	rules: Rows;
}

const plugin: SandboxedPlugin = {
	hooks: {
		"email:afterSend": async (event, ctx) => {
			const stored = await ctx.settings.get<Stored>(SETTINGS_KEY);
			if (stored === null || stored.notifier.length === 0) return;
			const m = event.message;
			try {
				const { sent } = await notify(stored, { from: "", to: [m.to, ...(m.cc ?? [])], subject: m.subject, body: m.text }, options(ctx));
				for (const s of sent) {
					if (!s.result.ok) ctx.log.warn("noroshi: notification failed", { notifier: s.notifier, error: s.result.error });
				}
			} catch (e) {
				if (!(e instanceof ConfigError)) throw e;
				ctx.log.error("noroshi: the stored settings are invalid", { issues: e.issues });
			}
		},
	},
	routes: {
		admin: {
			permission: "plugins:manage",
			handler: async (routeCtx, ctx) => {
				const input = routeCtx.input as { type?: unknown; action_id?: unknown; value?: unknown; values?: Record<string, unknown> } | undefined;
				const action = text(input?.action_id);
				let notices: Notice[] = [];
				let draft: Draft | undefined;
				if (input?.type === "form_submit" && /^save(:|$)/.test(action)) {
					notices = await save(ctx, input.values ?? {}, action.split(/[:,]/).slice(1));
				} else if (input?.type === "block_action" && /^(add|remove)_/.test(action)) {
					draft = draftOf(input.value);
				} else if (input?.type === "block_action" && input.action_id === "test") {
					notices = await sendTest(ctx);
				}
				return page(await ctx.settings.get<Stored>(SETTINGS_KEY), notices, draft);
			},
		},
	},
};

export default plugin;

/** The draft a button carries, or undefined when it is not one. */
function draftOf(value: unknown): Draft | undefined {
	const v = value as Partial<Draft> | null | undefined;
	const webhooks = rowsOf(v?.webhooks);
	const rules = rowsOf(v?.rules);
	return typeof v?.form === "string" && webhooks && rules ? { form: v.form, webhooks, rules } : undefined;
}

function rowsOf(value: unknown): Rows | undefined {
	const v = value as Partial<Rows> | null | undefined;
	if (!Number.isInteger(v?.count) || !Array.isArray(v?.removed)) return undefined;
	return { count: Math.min(v.count as number, MAX_ROWS), removed: v.removed.filter((i) => Number.isInteger(i)) };
}

/** The numbers of the rows on the page, in order. */
function shown(rows: Rows): number[] {
	return Array.from({ length: rows.count }, (_, i) => i).filter((i) => !rows.removed.includes(i));
}

/**
 * Stores the submitted form: `label_0`, `url_0`, … for the webhooks, `subject_0` and a toggle
 * `notify_<rule>_<webhook>` for the rules. `removed` names the rows to leave out (`w0`, `r1`), whose
 * values the admin still sends.
 */
async function save(ctx: PluginContext, values: Record<string, unknown>, removed: string[]): Promise<Notice[]> {
	const numbers = (pattern: RegExp, kind: string) =>
		[...new Set(Object.keys(values).flatMap((key) => pattern.exec(key)?.[1] ?? []))].filter((i) => !removed.includes(kind + i)).sort((a, b) => Number(a) - Number(b));
	const webhooks: WebhookRow[] = numbers(/^(?:label|url)_(\d+)$/, "w").map((i) => ({ key: i, label: text(values[`label_${i}`]), url: text(values[`url_${i}`]) }));
	const rules: RuleRow[] = numbers(/^(?:subject_|notify_)(\d+)(?:_\d+)?$/, "r").map((i) => ({
		subject: text(values[`subject_${i}`]),
		notify: webhooks.map((w) => w.key).filter((key) => values[`notify_${i}_${key}`] === true),
	}));
	const { stored, problems } = await build(webhooks, rules);
	await ctx.settings.set(SETTINGS_KEY, stored);
	return [{ ok: true, message: "Settings saved." }, ...problems.map((message) => ({ ok: false, message }))];
}

async function sendTest(ctx: PluginContext): Promise<Notice[]> {
	const stored = await ctx.settings.get<Stored>(SETTINGS_KEY);
	const { notifiers } = parseConfig(stored);
	const labels = new Map(webhooksOf(stored).map((w) => [w.name, w.label]));
	if (notifiers.size === 0) return [{ ok: false, message: "Add a webhook URL first." }];
	const notification = {
		title: "noroshi test",
		body: `A test notification from ${ctx.site.name} (${ctx.site.url}).`,
		from: "",
		to: [],
		date: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
		rule: "",
	};
	return Promise.all(
		[...notifiers.values()].map(async (n) => {
			const where = `${labels.get(n.name)} (${new URL(n.url).hostname})`;
			const result = await send(n, notification, options(ctx));
			return { ok: result.ok, message: result.ok ? `${where}: sent` : `${where}: failed, ${result.error}` };
		}),
	);
}

/** Block Kit for the settings page, with the notices of the last action on top. */
function page(stored: Stored | null, notices: Notice[], given?: Draft) {
	const saved = webhooksOf(stored);
	const savedRules = rulesOf(stored);
	// Before the first webhook is saved: one row of each, ready to send every mail to it
	const fresh = saved.length === 0;
	const draft = given ?? {
		form: `settings-${crypto.randomUUID()}`,
		webhooks: { count: fresh ? 1 : saved.length, removed: [] },
		rules: { count: fresh ? Math.max(savedRules.length, 1) : savedRules.length, removed: [] },
	};
	const { webhooks, rules } = draft;
	const webhookRows = shown(webhooks);

	const button = (action_id: string, label: string, change: Partial<Draft>) => ({ type: "button", action_id, label, style: "secondary", value: { ...draft, ...change } });
	const more = (rows: Rows): Rows => ({ ...rows, count: rows.count + 1 });
	const without = (rows: Rows, i: number): Rows => ({ ...rows, removed: [...rows.removed, i] });
	const removed = [...webhooks.removed.map((i) => `w${i}`), ...rules.removed.map((i) => `r${i}`)];

	return {
		blocks: [
			...notices.map((n) => ({ type: "banner", description: n.message, variant: n.ok ? "default" : "error" })),
			{ type: "header", text: "noroshi" },
			{
				type: "context",
				text: "Webhooks are the Slack and Discord webhook URLs. A rule sends the mail whose subject contains any of its texts to the webhooks switched on in it; without a text it sends all mail.",
			},
			{
				type: "form",
				block_id: draft.form,
				fields: [
					...webhookRows.flatMap((i, at) => [
						{ type: "text_input", action_id: `label_${i}`, label: `Webhook ${at + 1}: name`, placeholder: "ops-slack", initial_value: saved[i]?.label ?? "" },
						{
							type: "text_input",
							action_id: `url_${i}`,
							label: `Webhook ${at + 1}: URL`,
							placeholder: "https://hooks.slack.com/services/…",
							initial_value: saved[i]?.url ?? "",
						},
						button(`remove_webhook_${i}`, `− Remove webhook ${at + 1}`, { webhooks: without(webhooks, i) }),
					]),
					button("add_webhook", "+ Add webhook", { webhooks: more(webhooks) }),
					...shown(rules).flatMap((i, at) => [
						{
							type: "text_input",
							action_id: `subject_${i}`,
							label: `Rule ${at + 1}: subject contains (one per line, case-insensitive)`,
							multiline: true,
							placeholder: "All mail",
							initial_value: savedRules[i]?.subject ?? "",
						},
						// Toggles, because a checkbox group goes back to its saved values whenever the page is drawn again
						...webhookRows.map((w, wAt) => ({
							type: "toggle",
							action_id: `notify_${i}_${w}`,
							label: `Rule ${at + 1}: send to ${saved[w]?.label ?? `webhook ${wAt + 1}`}`,
							initial_value: fresh ? !given && i === 0 && w === 0 : (savedRules[i]?.notify.includes(saved[w]?.name ?? "") ?? false),
						})),
						button(`remove_rule_${i}`, `− Remove rule ${at + 1}`, { rules: without(rules, i) }),
					]),
					button("add_rule", "+ Add rule", { rules: more(rules) }),
				],
				submit: { label: "Save", action_id: removed.length > 0 ? `save:${removed.join(",")}` : "save" },
			},
			{ type: "divider" },
			{ type: "actions", elements: [{ type: "button", action_id: "test", label: "Send test", style: "secondary" }] },
		],
	};
}

function options(ctx: PluginContext) {
	const http = ctx.http;
	return { timeoutMs: TIMEOUT_MS, ...(http ? { fetch: ((url: string, init?: RequestInit) => http.fetch(url, init)) as typeof fetch } : {}) };
}

function text(v: unknown): string {
	return typeof v === "string" ? v : "";
}
