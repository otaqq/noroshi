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

/** Every text in the blocks, to look for a message without depending on the layout. */
function texts(response: unknown): string {
	return JSON.stringify(response);
}

describe("settings page", () => {
	it("shows the form, empty at first", async () => {
		const h = await start();
		const page = await h.admin.loadPage("/settings");
		expect(texts(page)).toContain('"action_id":"urls"');
		expect(texts(page)).toContain('"action_id":"words"');
		expect(texts(page)).toContain('"action_id":"test"');
	});

	it("saves, says so, and shows what was saved", async () => {
		const h = await start();
		const saved = await h.admin.submit("/settings", "save", { urls: `${SLACK}\n${DISCORD}`, words: "Wordfence" });
		expect(texts(saved)).toContain("Settings saved.");

		const page = await h.admin.loadPage("/settings");
		expect(texts(page)).toContain(JSON.stringify(`${SLACK}\n${DISCORD}`));
		expect(texts(page)).toContain('"initial_value":"Wordfence"');
	});

	it("says which lines were left out", async () => {
		const h = await start();
		const saved = await h.admin.submit("/settings", "save", { urls: `https://example.com/hook\n${SLACK}`, words: "" });
		expect(texts(saved)).toContain("Not a Slack or Discord webhook URL, left out: https://example.com/hook");
	});

	it("the test button sends to every URL and reports each", async () => {
		const h = await start();
		await h.admin.submit("/settings", "save", { urls: `${SLACK}\n${DISCORD}`, words: "never matches" });
		await h.http.respond(SLACK, new Response("ok"));
		await h.http.respond(DISCORD, new Response("unknown webhook", { status: 404 }));

		const tested = await h.admin.act("/settings", "test");

		expect(texts(tested)).toContain("slack (hooks.slack.com): sent");
		expect(texts(tested)).toContain("discord (discord.com): failed, HTTP 404: unknown webhook");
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

	it("forwards a mail whose subject has a word to every URL", async () => {
		const h = await start();
		await h.admin.submit("/settings", "save", { urls: `${SLACK}\n${DISCORD}`, words: "wordfence" });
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
				{ name: "Rule", value: "wordfence", inline: false },
			],
		});
	});

	it("leaves other mail alone", async () => {
		const h = await start();
		await h.admin.submit("/settings", "save", { urls: SLACK, words: "backup" });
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
		await h.admin.submit("/settings", "save", { urls: SLACK, words: "" });
		await h.http.respond(SLACK, new Response("no_service", { status: 500 }));
		await expect(h.transport.invokeHook("email:afterSend", { message, source: "forms" })).resolves.not.toThrow();
	});
});
