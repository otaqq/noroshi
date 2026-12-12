import { expect, it } from "vitest";
import { ConfigError, notify } from "../src/index.ts";

const config = {
	notifier: [
		{ name: "slack", type: "slack", url: "https://example.com/slack" },
		{ name: "hook", type: "webhook", url: "https://example.com/hook" },
	],
	rule: [
		{ name: "wordfence", subject: "wordfence", notify: ["slack"], continue: true },
		{ name: "all", notify: ["slack", "hook"] },
	],
};

function recorder(status = 200) {
	const bodies = new Map<string, unknown>();
	const fetch = (async (url: string, init?: RequestInit) => {
		bodies.set(url, JSON.parse(String(init?.body)));
		return new Response("", { status });
	}) as typeof globalThis.fetch;
	return { bodies, fetch };
}

it("sends to every notifier of the matched rules, once each, naming the first rule that asked for it", async () => {
	const r = recorder();
	const got = await notify(
		config,
		{ from: "wp@example.com", to: ["admin@example.com"], subject: "Wordfence alert", body: "text", date: "2026-11-04T05:36:17+09:00" },
		{ fetch: r.fetch },
	);

	expect(got).toEqual({
		rules: ["wordfence", "all"],
		sent: [
			{ notifier: "slack", rule: "wordfence", result: { ok: true, retryable: false } },
			{ notifier: "hook", rule: "all", result: { ok: true, retryable: false } },
		],
	});
	expect(r.bodies.get("https://example.com/hook")).toEqual({
		source: "noroshi",
		rule: "all",
		title: "Wordfence alert",
		body: "text",
		from: "wp@example.com",
		to: ["admin@example.com"],
		date: "2026-11-04T05:36:17+09:00",
	});
});

it("dates the notification now when the mail has no date, in UTC without fractions", async () => {
	const r = recorder();
	await notify(config, { from: "a@b", subject: "x" }, { fetch: r.fetch });
	const body = r.bodies.get("https://example.com/hook") as { date: string; to: string[]; body: string };
	expect(body.date).toMatch(/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/);
	expect(body.to).toEqual([]);
	expect(body.body).toBe("");
});

it("takes a Date as the date", async () => {
	const r = recorder();
	await notify(config, { from: "a@b", subject: "x", date: new Date(Date.UTC(2026, 11, 12, 3, 4, 5, 678)) }, { fetch: r.fetch });
	expect((r.bodies.get("https://example.com/hook") as { date: string }).date).toBe("2026-12-12T03:04:05Z");
});

it("a failure is reported, not thrown", async () => {
	const got = await notify(config, { from: "a@b", subject: "x" }, { fetch: recorder(500).fetch });
	expect(got.sent.map((s) => s.result)).toEqual([
		{ ok: false, error: "HTTP 500", retryable: true },
		{ ok: false, error: "HTTP 500", retryable: true },
	]);
});

it("no matching rule sends nothing", async () => {
	const r = recorder();
	const got = await notify({ ...config, rule: [{ name: "only", subject: "nothing like it", notify: ["slack"] }] }, { from: "a@b", subject: "x" }, { fetch: r.fetch });
	expect(got).toEqual({ rules: [], sent: [] });
	expect(r.bodies.size).toBe(0);
});

it("an invalid config throws, listing every problem", async () => {
	const bad = { notifier: [{ name: "x", type: "fax" }], rule: [{ name: "r", notify: ["nobody"] }] };
	const err = await notify(bad, { from: "a@b", subject: "x" }, { fetch: recorder().fetch }).catch((e: unknown) => e);
	expect(err).toBeInstanceOf(ConfigError);
	expect((err as ConfigError).issues).toEqual(['notifier "x": unknown type "fax"', 'rule "r": unknown notifier "nobody"']);
});

it("sends to the notifiers at the same time", async () => {
	let open = 0;
	let most = 0;
	const fetch = (async () => {
		open++;
		most = Math.max(most, open);
		await new Promise((r) => setTimeout(r, 20));
		open--;
		return new Response("");
	}) as typeof globalThis.fetch;
	await notify(config, { from: "a@b", subject: "x" }, { fetch });
	expect(most).toBe(2);
});
