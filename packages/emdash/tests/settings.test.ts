import { type NotifierConfig, parseConfig } from "@noroshi/core";
import { describe, expect, it } from "vitest";
import { build, type RuleRow, rulesOf, typeOf, webhooksOf } from "../src/settings.ts";

const SLACK = "https://hooks.slack.com/services/T0/B0/x";
const DISCORD = "https://discord.com/api/webhooks/1/x";

describe("typeOf", () => {
	it("knows Slack and Discord webhook URLs", () => {
		expect(typeOf(SLACK)).toBe("slack");
		expect(typeOf(DISCORD)).toBe("discord");
		expect(typeOf("https://discordapp.com/api/webhooks/1/x")).toBe("discord");
		expect(typeOf("HTTPS://Hooks.Slack.com/services/T0/B0/x")).toBe("slack");
	});

	it("takes nothing else", () => {
		for (const url of ["https://example.com/hook", "http://hooks.slack.com/services/x", "https://discord.com/channels/1", "https://evil.example/hooks.slack.com/", "not a url"]) {
			expect(typeOf(url), url).toBeNull();
		}
	});
});

/** The name the WordPress plugin gives the same URL: its type and the first 12 hex digits of its SHA-256. */
const SLACK_NAME = "slack-46e1e49dd424";
const DISCORD_NAME = "discord-3f69c0d96303";

const slack = { key: "0", label: "ops-slack", url: SLACK };
const discord = { key: "1", label: "ops-discord", url: DISCORD };
const rule = (subject: string, ...notify: string[]): RuleRow => ({ subject, notify });

describe("build", () => {
	it("one notifier per webhook, and rules that name the webhooks they send to", async () => {
		const { stored, problems } = await build([slack, { ...discord, url: ` ${DISCORD} ` }], [rule(" Wordfence ", "0", "1"), rule("Contact", "1"), rule("", "0")]);
		expect(problems).toEqual([]);
		expect(stored).toEqual({
			notifier: [
				{ name: SLACK_NAME, type: "slack", url: SLACK, label: "ops-slack" },
				{ name: DISCORD_NAME, type: "discord", url: DISCORD, label: "ops-discord" },
			],
			rule: [
				{ name: "Wordfence", subject: "Wordfence", notify: [SLACK_NAME, DISCORD_NAME], continue: true },
				{ name: "Contact", subject: "Contact", notify: [DISCORD_NAME], continue: true },
				{ name: "all", notify: [SLACK_NAME], continue: true },
			],
		});
		expect(parseConfig(stored).issues).toEqual([]);
		expect(webhooksOf(stored)).toEqual([
			{ name: SLACK_NAME, label: "ops-slack", url: SLACK },
			{ name: DISCORD_NAME, label: "ops-discord", url: DISCORD },
		]);
	});

	it("a notifier keeps its name when it is relabelled or others go, and another URL never gets it", async () => {
		const names = async (...rows: Array<typeof slack>) => (await build(rows, [])).stored.notifier.map((n) => n.name);
		expect(await names({ ...discord, label: "renamed" })).toEqual([DISCORD_NAME]);
		expect(await names({ ...slack, url: "https://hooks.slack.com/services/T0/B0/y" })).not.toContain(SLACK_NAME);
	});

	it("the same URL twice is kept once, and rules may name either", async () => {
		const { stored } = await build([slack, { ...slack, key: "1", label: "again" }], [rule("a", "1"), rule("b", "0", "1")]);
		expect(stored.notifier.map((n) => n.label)).toEqual(["ops-slack"]);
		expect(stored.rule.map((r) => r.notify)).toEqual([[SLACK_NAME], [SLACK_NAME]]);
	});

	it("a webhook without a name gets its type, and equal names a number", async () => {
		const other = { key: "2", label: "", url: "https://hooks.slack.com/services/T0/B0/y" };
		const { stored } = await build([{ ...slack, label: "" }, { ...discord, label: "slack" }, other], [rule("", "0")]);
		expect(stored.notifier.map((n) => n.label)).toEqual(["slack", "slack-2", "slack-3"]);
	});

	it("leaves out what is no Slack or Discord webhook, and the rule stays without it", async () => {
		const { stored, problems } = await build([{ key: "0", label: "x", url: "https://example.com/hook" }, { key: "1", label: "y", url: "" }, { ...slack, key: "2" }], [rule("a", "0"), rule("b", "0", "2")]);
		expect(stored.notifier.map((n) => n.name)).toEqual([SLACK_NAME]);
		expect(stored.rule.map((r) => r.notify)).toEqual([[], [SLACK_NAME]]);
		expect(parseConfig(stored).issues).toEqual([]);
		expect(problems).toEqual([
			"Not a Slack or Discord webhook URL, left out: https://example.com/hook",
			"No webhook URL, left out: y",
			"No webhook chosen, so nothing is sent for: a",
		]);
	});

	it("blank rows are left out without a word", async () => {
		expect(await build([{ key: "0", label: "", url: " " }], [rule("", "0"), rule(" ")])).toEqual({ stored: { notifier: [], rule: [] }, problems: [] });
	});

	it("webhooks without a rule: says that nothing is sent", async () => {
		expect((await build([slack], [])).problems).toEqual(["There is no rule yet, so nothing is sent. Add one."]);
	});
});

describe("rules with several texts", () => {
	it("each line is a stored rule, and neighbours that send to the same webhooks are shown as one", async () => {
		const rows = [rule(" Wordfence\r\n\n Backup \nWordfence", "0", "1"), rule("", "0", "1"), rule("Contact", "1")];
		const { stored } = await build([slack, discord], rows);
		expect(stored.rule.map((r) => r.subject)).toEqual(["Wordfence", "Backup", undefined, "Contact"]);
		expect(rulesOf(stored)).toEqual([
			{ subject: "Wordfence\nBackup", notify: [SLACK_NAME, DISCORD_NAME] },
			{ subject: "", notify: [SLACK_NAME, DISCORD_NAME] },
			{ subject: "Contact", notify: [DISCORD_NAME] },
		]);
	});

	it("without a webhook: one message for the rule", async () => {
		expect((await build([slack], [rule("a\nb")])).problems).toEqual(["No webhook chosen, so nothing is sent for: a, b"]);
	});

	it("nothing stored: nothing", () => {
		expect(rulesOf(null)).toEqual([]);
	});
});

describe("webhooksOf", () => {
	it("settings of 0.1.x have no labels: the type, numbered", () => {
		const notifier: NotifierConfig[] = [
			{ name: "slack-a", type: "slack", url: SLACK },
			{ name: "slack-b", type: "slack", url: `${SLACK}2` },
			{ name: "discord-c", type: "discord", url: DISCORD },
		];
		expect(webhooksOf({ notifier, rule: [] }).map((w) => w.label)).toEqual(["slack", "slack-2", "discord"]);
	});

	it("nothing stored: nothing", () => {
		expect(webhooksOf(null)).toEqual([]);
	});
});
