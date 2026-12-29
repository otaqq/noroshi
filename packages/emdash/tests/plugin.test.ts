import { afterEach, describe, expect, it } from "vitest";

import { createPluginRuntimeTestHost, type PluginRuntimeTestHost } from "@emdash-cms/plugin-test";

const SLACK = "https://hooks.slack.com/services/T0/B0/x";
const DISCORD = "https://discord.com/api/webhooks/1/x";

let host: PluginRuntimeTestHost | undefined;

afterEach(async () => {
	await host?.dispose();
	host = undefined;
});

async function start(): Promise<PluginRuntimeTestHost> {
	host = await createPluginRuntimeTestHost({ site: { name: "Example", url: "https://example.com" } });
	await host.actions.plugin.activate();
	return host;
}

function bodies(h: PluginRuntimeTestHost): Array<{ url: string; body: Record<string, unknown> }> {
	return h.http.requests().map((r) => ({ url: r.url, body: JSON.parse(new TextDecoder().decode(r.body)) }));
}

type Values = Record<string, string | boolean>;

/** The form's values, as the page names them: webhooks, then rules with the webhooks they send to. */
function form(urls: string[], rules: Array<[subject: string, ...webhooks: number[]]>): Values {
	return Object.fromEntries([
		...urls.flatMap((url, i) => [
			[`label_${i}`, `hook${i}`],
			[`url_${i}`, url],
		]),
		...rules.flatMap(([subject, ...on], i) => [[`subject_${i}`, subject], ...on.map((w) => [`notify_${i}_${w}`, true])]),
	]);
}

/** Every text in the blocks, to look for a message without depending on the layout. */
function texts(response: unknown): string {
	return JSON.stringify(response);
}

interface Field {
	type: string;
	action_id: string;
	label: string;
	value?: unknown;
	initial_value?: unknown;
}
interface Form {
	type: string;
	block_id: string;
	fields: Field[];
	submit: { action_id: string };
}

function formOf(page: unknown): Form {
	const found = (page as { blocks: Form[] }).blocks.find((b) => b.type === "form");
	if (!found) throw new Error("no form");
	return found;
}

/** The form's inputs and what they start with. */
function inputs(page: unknown): Record<string, unknown> {
	return Object.fromEntries(
		formOf(page)
			.fields.filter((f) => f.type !== "button")
			.map((f) => [f.action_id, f.initial_value]),
	);
}

function labelOf(page: unknown, actionId: string): string | undefined {
	return formOf(page).fields.find((f) => f.action_id === actionId)?.label;
}

describe("settings page", () => {
	const load = (h: PluginRuntimeTestHost) => h.admin.loadPage("/settings");
	const submit = (h: PluginRuntimeTestHost, values: Values, action = "save") => h.admin.submit("/settings", action, values);
	const press = (h: PluginRuntimeTestHost, page: unknown, actionId: string) =>
		h.admin.act("/settings", actionId, { value: formOf(page).fields.find((f) => f.action_id === actionId)?.value });

	it("starts with a webhook and a rule that sends all mail to it", async () => {
		const h = await start();
		const page = await load(h);
		expect(inputs(page)).toEqual({ label_0: "", url_0: "", subject_0: "", notify_0_0: true });
		expect(texts(page)).toContain('"action_id":"test"');
		const saved = await submit(h, { ...(inputs(page) as Values), url_0: SLACK });
		expect(inputs(saved)).toEqual({ label_0: "slack", url_0: SLACK, subject_0: "", notify_0_0: true });
	});

	it("saves, says so, and shows what was saved", async () => {
		const h = await start();
		const saved = await submit(h, form([SLACK, DISCORD], [["Wordfence\nBackup", 0, 1], ["Contact", 1]]));
		expect(texts(saved)).toContain("Settings saved.");
		const page = await load(h);
		expect(inputs(page)).toEqual({
			label_0: "hook0",
			url_0: SLACK,
			label_1: "hook1",
			url_1: DISCORD,
			subject_0: "Wordfence\nBackup",
			notify_0_0: true,
			notify_0_1: true,
			subject_1: "Contact",
			notify_1_0: false,
			notify_1_1: true,
		});
		expect(labelOf(page, "notify_1_1")).toBe("Rule 2: send to hook1");
	});

	it("+ adds a webhook that the rules can send to before it is saved", async () => {
		const h = await start();
		const loaded = await submit(h, form([SLACK], [["a", 0]]));
		const added = await press(h, await press(h, loaded, "add_webhook"), "add_rule");
		// What was typed stays for as long as the form keeps its id
		expect(formOf(added).block_id).toBe(formOf(loaded).block_id);
		expect(inputs(added)).toMatchObject({ url_1: "", notify_0_1: false, subject_1: "", notify_1_0: false, notify_1_1: false });
		expect(labelOf(added, "notify_0_1")).toBe("Rule 1: send to webhook 2");
		expect(inputs(await load(h))).not.toHaveProperty("url_1");

		const saved = await submit(h, form([SLACK, DISCORD], [["a", 0], ["b", 1]]), formOf(added).submit.action_id);
		expect(inputs(saved)).toMatchObject({ url_1: DISCORD, notify_0_1: false, subject_1: "b", notify_1_0: false, notify_1_1: true });
		expect(formOf(saved).block_id).not.toBe(formOf(added).block_id);
	});

	it("− removes a webhook from the rules too, and only Save stores it", async () => {
		const h = await start();
		const values = form([SLACK, DISCORD], [["a", 0], ["b", 0, 1], ["c", 1]]);
		const loaded = await submit(h, values);
		const removed = await press(h, await press(h, loaded, "remove_webhook_0"), "remove_rule_2");
		expect(inputs(removed)).toEqual({ label_1: "hook1", url_1: DISCORD, subject_0: "a", notify_0_1: false, subject_1: "b", notify_1_1: true });
		expect(labelOf(removed, "url_1")).toBe("Webhook 1: URL");
		expect(inputs(await load(h))).toHaveProperty("url_1");

		// The admin still sends the removed rows' values
		const saved = await submit(h, values, formOf(removed).submit.action_id);
		expect(texts(saved)).toContain("No webhook chosen, so nothing is sent for: a");
		expect(inputs(saved)).toEqual({ label_0: "hook1", url_0: DISCORD, subject_0: "a", notify_0_0: false, subject_1: "b", notify_1_0: true });
	});

	it("everything can be removed", async () => {
		const h = await start();
		const values = form([SLACK], [["", 0]]);
		const removed = await press(h, await press(h, await submit(h, values), "remove_webhook_0"), "remove_rule_0");
		expect(inputs(removed)).toEqual({});
		await submit(h, values, formOf(removed).submit.action_id);
		expect(texts(await load(h))).not.toContain(SLACK);
	});

	it("a button value that is no draft shows the saved page", async () => {
		const h = await start();
		await submit(h, form([SLACK], [["", 0]]));
		expect(inputs(await h.admin.act("/settings", "add_rule", { value: { form: "x", webhooks: 1 } }))).toHaveProperty("url_0", SLACK);
	});

	it("says what was left out", async () => {
		const h = await start();
		const saved = await submit(h, form(["https://example.com/hook", SLACK], [["", 1]]));
		expect(texts(saved)).toContain("Not a Slack or Discord webhook URL, left out: https://example.com/hook");
	});

	it("the test button sends to every URL and reports each", async () => {
		const h = await start();
		await h.admin.submit("/settings", "save", form([SLACK, DISCORD], [["never matches", 0]]));
		await h.http.respond(SLACK, new Response("ok"));
		await h.http.respond(DISCORD, new Response("unknown webhook", { status: 404 }));

		const tested = await h.admin.act("/settings", "test");

		expect(texts(tested)).toContain("hook0 (hooks.slack.com): sent");
		expect(texts(tested)).toContain("hook1 (discord.com): failed, HTTP 404: unknown webhook");
		const sent = bodies(h);
		expect(sent.map((s) => s.url).sort()).toEqual([DISCORD, SLACK].sort());
		expect(sent.find((s) => s.url === SLACK)?.body.text).toBe("noroshi test");
	});

	it("the test button without URLs asks for one", async () => {
		const h = await start();
		expect(texts(await h.admin.act("/settings", "test"))).toContain("Add a webhook URL first.");
	});
});

describe("email:afterSend", () => {
	const message = { to: "owner@example.com", cc: ["ops@example.com"], subject: "[Wordfence] login", text: "A user logged in.\n" };

	it("forwards a mail once to every webhook of the rules it matches", async () => {
		const h = await start();
		await h.admin.submit("/settings", "save", form([SLACK, DISCORD], [["wordfence", 0], ["login", 0, 1]]));
		await h.http.respond(SLACK, new Response("ok"));
		await h.http.respond(DISCORD, new Response(null, { status: 204 }));

		await h.transport.invokeHook("email:afterSend", { message, source: "forms" });

		const sent = bodies(h);
		expect(sent).toHaveLength(2);
		const discord = sent.find((s) => s.url === DISCORD)?.body as { embeds: Array<Record<string, unknown>> };
		expect(discord.embeds[0]).toMatchObject({
			title: "[Wordfence] login",
			description: "A user logged in.",
			fields: [
				{ name: "To", value: "owner@example.com, ops@example.com", inline: false },
				{ name: "Rule", value: "login", inline: false },
			],
		});
	});

	it("forwards only to the webhooks of the matching rule", async () => {
		const h = await start();
		await h.admin.submit("/settings", "save", form([SLACK, DISCORD], [["contact", 0], ["wordfence", 1]]));
		await h.http.respond(DISCORD, new Response(null, { status: 204 }));

		await h.transport.invokeHook("email:afterSend", { message, source: "forms" });

		expect(bodies(h).map((s) => s.url)).toEqual([DISCORD]);
	});

	it("leaves other mail alone", async () => {
		const h = await start();
		await h.admin.submit("/settings", "save", form([SLACK], [["backup", 0]]));
		await h.transport.invokeHook("email:afterSend", { message, source: "forms" });
		expect(h.http.requests()).toEqual([]);
	});

	it("does nothing before it is set up", async () => {
		const h = await start();
		await h.transport.invokeHook("email:afterSend", { message, source: "forms" });
		expect(h.http.requests()).toEqual([]);
	});

	it("a failed send does not throw", async () => {
		const h = await start();
		await h.admin.submit("/settings", "save", form([SLACK], [["", 0]]));
		await h.http.respond(SLACK, new Response("no_service", { status: 500 }));
		await expect(h.transport.invokeHook("email:afterSend", { message, source: "forms" })).resolves.not.toThrow();
	});
});
