/**
 * noroshi-emdash: forwards the mail the site sends (`email:afterSend`) to Slack and Discord when its
 * subject contains one of the configured words, through @noroshi/core. The settings page takes the
 * webhook URLs and the words, and sends a test notification.
 *
 * EmDash's own system mail (magic links, invites) goes straight to the email transport and never
 * reaches `email:afterSend`, so it is not forwarded (docs/design.md, "EmDash notes").
 */
import { ConfigError, notify, parseConfig, send } from "@noroshi/core";
import type { PluginContext, SandboxedPlugin } from "emdash/plugin";
import { build, SETTINGS_KEY, type Stored } from "./settings.ts";

/**
 * EmDash stops an after-hook at 5 s; the notifiers are sent to at the same time, each with this
 * timeout, so they finish before that.
 */
const TIMEOUT_MS = 4000;

type Notice = { ok: boolean; message: string };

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
				const input = routeCtx.input as { type?: unknown; action_id?: unknown; values?: Record<string, unknown> } | undefined;
				let notices: Notice[] = [];
				if (input?.type === "form_submit" && input.action_id === "save") {
					notices = await save(ctx, text(input.values?.urls), text(input.values?.words));
				} else if (input?.type === "block_action" && input.action_id === "test") {
					notices = await sendTest(ctx);
				}
				return page(await ctx.settings.get<Stored>(SETTINGS_KEY), notices);
			},
		},
	},
};

export default plugin;

async function save(ctx: PluginContext, urls: string, words: string): Promise<Notice[]> {
	const { stored, leftOut } = await build(urls, words);
	await ctx.settings.set(SETTINGS_KEY, stored);
	return [
		{ ok: true, message: "Settings saved." },
		...leftOut.map((url) => ({ ok: false, message: `Not a Slack or Discord webhook URL, left out: ${url}` })),
	];
}

async function sendTest(ctx: PluginContext): Promise<Notice[]> {
	const { notifiers } = parseConfig(await ctx.settings.get<Stored>(SETTINGS_KEY));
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
			const where = `${n.type} (${new URL(n.url).hostname})`;
			const result = await send(n, notification, options(ctx));
			return { ok: result.ok, message: result.ok ? `${where}: sent` : `${where}: failed, ${result.error}` };
		}),
	);
}

/** Block Kit for the settings page, with the notices of the last action on top. */
function page(stored: Stored | null, notices: Notice[]) {
	return {
		blocks: [
			...notices.map((n) => ({ type: "banner", description: n.message, variant: n.ok ? "default" : "error" })),
			{ type: "header", text: "noroshi" },
			{ type: "context", text: "Webhook URLs: one per line. Slack and Discord webhooks only." },
			{
				type: "context",
				text: "Subject contains: one per line, case-insensitive. Mail whose subject contains any of them is forwarded. Empty: all mail.",
			},
			{
				type: "form",
				block_id: "settings",
				fields: [
					{
						type: "text_input",
						action_id: "urls",
						label: "Webhook URLs",
						multiline: true,
						placeholder: "https://hooks.slack.com/services/…",
						initial_value: (stored?.notifier ?? []).map((n) => n.url).join("\n"),
					},
					{ type: "text_input", action_id: "words", label: "Subject contains", multiline: true, initial_value: (stored?.words ?? []).join("\n") },
				],
				submit: { label: "Save", action_id: "save" },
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
