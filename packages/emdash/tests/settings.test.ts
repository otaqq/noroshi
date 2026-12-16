import { parseConfig } from "@noroshi/core";
import { describe, expect, it } from "vitest";
import { build, typeOf } from "../src/settings.ts";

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

describe("build", () => {
	it("one notifier per URL and one rule per word, all to every notifier", async () => {
		const { stored, leftOut } = await build(`${SLACK}\n\n ${DISCORD} \n`, "Wordfence\n Backup failed \n");
		expect(leftOut).toEqual([]);
		expect(stored).toEqual({
			notifier: [
				{ name: SLACK_NAME, type: "slack", url: SLACK },
				{ name: DISCORD_NAME, type: "discord", url: DISCORD },
			],
			rule: [
				{ name: "Wordfence", subject: "Wordfence", notify: [SLACK_NAME, DISCORD_NAME] },
				{ name: "Backup failed", subject: "Backup failed", notify: [SLACK_NAME, DISCORD_NAME] },
			],
			words: ["Wordfence", "Backup failed"],
		});
		expect(parseConfig(stored).issues).toEqual([]);
	});

	it("a notifier keeps its name when others move or go, and a removed URL's name is not reused", async () => {
		const other = "https://hooks.slack.com/services/T0/B0/y";
		const before = (await build(`${SLACK}\n${DISCORD}`, "")).stored.notifier;
		const after = (await build(`${DISCORD}\n${other}`, "")).stored.notifier;
		expect(after[0]).toEqual(before[1]);
		expect(after.map((n) => n.name)).not.toContain(before[0]?.name);
	});

	it("the same URL twice is kept once", async () => {
		const { stored } = await build(`${SLACK}\n${SLACK}`, "");
		expect(stored.notifier).toEqual([{ name: SLACK_NAME, type: "slack", url: SLACK }]);
		expect(stored.rule).toEqual([{ name: "all", notify: [SLACK_NAME] }]);
	});

	it("no words: every mail", async () => {
		expect((await build(SLACK, "")).stored.rule).toEqual([{ name: "all", notify: [SLACK_NAME] }]);
	});

	it("no URLs: no rules, the words are kept", async () => {
		expect((await build("", "a")).stored).toEqual({ notifier: [], rule: [], words: ["a"] });
	});

	it("leaves out what is not a Slack or Discord webhook and says so", async () => {
		const { stored, leftOut } = await build(`https://example.com/hook\n${SLACK}`, "");
		expect(stored.notifier.map((n) => n.name)).toEqual([SLACK_NAME]);
		expect(leftOut).toEqual(["https://example.com/hook"]);
	});
});
