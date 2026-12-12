import { describe, expect, it } from "vitest";
import { PAYLOAD_TYPES, payload } from "../src/index.ts";
import { type FixtureText, fixtures, text } from "./fixtures.ts";

type PayloadFixture = {
	cases: Array<{
		name: string;
		notification: {
			title: FixtureText;
			body: FixtureText;
			from: FixtureText;
			to: FixtureText[];
			date: string | null;
			rule: string;
			mailbox: string | null;
		};
		expect: Record<string, unknown>;
	}>;
};

describe("shared fixtures", () => {
	for (const { file, fixture } of fixtures<PayloadFixture>("payloads")) {
		for (const c of fixture.cases) {
			for (const type of PAYLOAD_TYPES) {
				it(`${file}: ${c.name} (${type})`, () => {
					const n = c.notification;
					const got = payload(type, {
						title: text(n.title),
						body: text(n.body),
						from: text(n.from),
						to: n.to.map(text),
						rule: n.rule,
						...(n.date === null ? {} : { date: n.date }),
						...(n.mailbox === null ? {} : { mailbox: n.mailbox }),
					});
					// Through JSON, as it is sent: key order does not count, toEqual ignores it.
					expect(JSON.parse(JSON.stringify(got))).toEqual(c.expect[type]);
				});
			}
		}
	}
});
