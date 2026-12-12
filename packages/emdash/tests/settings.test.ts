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

describe("build", () => {
	it("one notifier per URL and one rule per word, all to every notifier", () => {
		const { stored, leftOut } = build(`${SLACK}\n\n ${DISCORD} \n`, "Wordfence\n Backup failed \n");
		expect(leftOut).toEqual([]);
		expect(stored).toEqual({
			notifier: [
				{ name: "slack-1", type: "slack", url: SLACK },
				{ name: "discord-2", type: "discord", url: DISCORD },
			],
			rule: [
				{ name: "Wordfence", subject: "Wordfence", notify: ["slack-1", "discord-2"] },
				{ name: "Backup failed", subject: "Backup failed", notify: ["slack-1", "discord-2"] },
			],
			words: ["Wordfence", "Backup failed"],
		});
		expect(parseConfig(stored).issues).toEqual([]);
	});

	it("no words: every mail", () => {
		expect(build(SLACK, "").stored.rule).toEqual([{ name: "all", notify: ["slack-1"] }]);
	});

	it("no URLs: no rules, the words are kept", () => {
		expect(build("", "a").stored).toEqual({ notifier: [], rule: [], words: ["a"] });
	});

	it("leaves out what is not a Slack or Discord webhook and says so", () => {
		const { stored, leftOut } = build(`https://example.com/hook\n${SLACK}`, "");
		expect(stored.notifier.map((n) => n.name)).toEqual(["slack-1"]);
		expect(leftOut).toEqual(["https://example.com/hook"]);
	});
});
