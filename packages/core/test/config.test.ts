import { describe, expect, it } from "vitest";
import { parseConfig, parseNotifier } from "../src/index.ts";

it("a webhook with headers", () => {
	const issues: string[] = [];
	const n = parseNotifier({ name: "hook", type: "webhook", url: "https://example.com/x", headers: { Authorization: "Bearer t" } }, issues);
	expect(issues).toEqual([]);
	expect(n).toEqual({ name: "hook", type: "webhook", url: "https://example.com/x", headers: { Authorization: "Bearer t" } });
});

describe("invalid notifiers are rejected", () => {
	const cases: Array<[string, unknown, string]> = [
		["no name", { type: "slack" }, "notifier: `name` is required"],
		["type not supported", { name: "n", type: "teams", url: "https://example.com/x" }, 'notifier "n": type "teams" is not available in @noroshi/core yet (slack, discord, webhook)'],
		["unknown type", { name: "n", type: "fax", url: "https://example.com/x" }, 'notifier "n": unknown type "fax"'],
		["no url", { name: "n", type: "slack" }, 'notifier "n": `url` must be an http or https URL'],
		["not http", { name: "n", type: "slack", url: "ftp://example.com/x" }, 'notifier "n": `url` must be an http or https URL'],
		["not a URL", { name: "n", type: "slack", url: "https://" }, 'notifier "n": `url` must be an http or https URL'],
		["headers on slack", { name: "n", type: "slack", url: "https://example.com/x", headers: { A: "b" } }, 'notifier "n": `headers` is for webhook only'],
		["bad header", { name: "n", type: "webhook", url: "https://example.com/x", headers: { A: 1 } }, 'notifier "n": `headers` must map header names to strings'],
	];
	for (const [name, config, message] of cases) {
		it(name, () => {
			const issues: string[] = [];
			expect(parseNotifier(config, issues)).toBeNull();
			expect(issues).toEqual([message]);
		});
	}
});

it("parseConfig keeps notifiers by name and rules in order", () => {
	const got = parseConfig({
		notifier: [
			{ name: "slack", type: "slack", url: "https://example.com/s" },
			{ name: "discord", type: "discord", url: "https://example.com/d" },
		],
		rule: [
			{ name: "a", subject: "a", notify: ["slack"] },
			{ name: "b", notify: ["discord"] },
		],
	});
	expect(got.issues).toEqual([]);
	expect([...got.notifiers.keys()]).toEqual(["slack", "discord"]);
	expect(got.rules.map((r) => r.name)).toEqual(["a", "b"]);
});

it("parseConfig skips and reports invalid entries", () => {
	const got = parseConfig({
		notifier: [{ name: "x", type: "fax", url: "https://example.com/x" }, "nope"],
		rule: [{ name: "r" }, { name: "ok", notify: [] }],
	});
	expect(got.notifiers.size).toBe(0);
	expect(got.rules.map((r) => r.name)).toEqual(["ok"]);
	expect(got.issues).toEqual([
		'notifier "x": unknown type "fax"',
		"notifier: each entry must be an object",
		'rule "r": `notify` must be a list of notifier names',
	]);
});

it("parseConfig takes anything that is not an object as empty", () => {
	expect(parseConfig(null)).toEqual({ notifiers: new Map(), rules: [], issues: [] });
});
