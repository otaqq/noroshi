import { describe, expect, it } from "vitest";
import { evaluate, parseRule, type Mail, type RuleConfig } from "../src/index.ts";
import { fixtures } from "./fixtures.ts";

type RuleFixture = {
	config: { rule: RuleConfig[] };
	cases: Array<{
		name: string;
		mail: { from: string; to?: string[]; subject: string; mailbox?: string };
		expect: { rules: string[]; notify: string[]; delete: string | null };
	}>;
};

function rule(config: RuleConfig) {
	const issues: string[] = [];
	const parsed = parseRule(config, issues);
	expect(issues).toEqual([]);
	if (parsed === null) throw new Error("rule rejected");
	return parsed;
}

function mail(subject: string, from = "", to: string[] = []): Mail {
	return { from, to, subject };
}

describe("shared fixtures", () => {
	for (const { file, fixture } of fixtures<RuleFixture>("rules")) {
		for (const c of fixture.cases) {
			it(`${file}: ${c.name}`, () => {
				const rules = fixture.config.rule.map(rule);
				const got = evaluate(rules, { from: c.mail.from, to: c.mail.to ?? [], subject: c.mail.subject, ...(c.mail.mailbox === undefined ? {} : { mailbox: c.mail.mailbox }) });
				expect(got).toEqual(c.expect);
			});
		}
	}
});

describe("subject_regex", () => {
	it("may contain slashes", () => {
		const r = rule({ name: "path", subject_regex: "^/var/(log|backups)/", notify: [] });
		expect(r.matches(mail("/var/backups/ failed"))).toBe(true);
		expect(r.matches(mail("/tmp/x"))).toBe(false);
	});

	it("is case-sensitive unless it starts with (?i)", () => {
		expect(rule({ name: "r", subject_regex: "Alert", notify: [] }).matches(mail("ALERT"))).toBe(false);
		expect(rule({ name: "r", subject_regex: "(?i)alert", notify: [] }).matches(mail("ALERT"))).toBe(true);
	});

	it("matches characters, not UTF-16 units", () => {
		expect(rule({ name: "r", subject_regex: "^.{6}$", notify: [] }).matches(mail("不正ログイン"))).toBe(true);
		expect(rule({ name: "r", subject_regex: "^.$", notify: [] }).matches(mail("😀"))).toBe(true);
	});

	it("wins over subject", () => {
		const r = rule({ name: "r", subject: "a", subject_regex: "b", notify: [] });
		expect(r.matches(mail("a"))).toBe(false);
		expect(r.matches(mail("b"))).toBe(true);
	});

	it("takes (?s) and (?m) at the start, as Rust and PCRE do", () => {
		expect(rule({ name: "r", subject_regex: "(?s)a.b", notify: [] }).matches(mail("a\nb"))).toBe(true);
		expect(rule({ name: "r", subject_regex: "(?im)^B$", notify: [] }).matches(mail("a\nb"))).toBe(true);
	});
});

it("text conditions ignore case beyond ASCII", () => {
	expect(rule({ name: "r", subject: "Ärger", notify: [] }).matches(mail("GROSSER ÄRGER"))).toBe(true);
});

describe("invalid rules are rejected", () => {
	const cases: Array<[string, unknown, string]> = [
		["no name", { notify: [] }, "rule: `name` is required"],
		["no notify", { name: "r" }, 'rule "r": `notify` must be a list of notifier names'],
		["notify not names", { name: "r", notify: [1] }, 'rule "r": `notify` must be a list of notifier names'],
		["empty condition", { name: "r", from: "", notify: [] }, 'rule "r": `from` is empty (it would match everything; remove it instead)'],
		["condition not a string", { name: "r", subject: 1, notify: [] }, 'rule "r": `subject` must be a string'],
		["bad regex", { name: "r", subject_regex: "(", notify: [] }, 'rule "r": `subject_regex` is not a valid regex'],
		["flag in the middle", { name: "r", subject_regex: "a(?i)b", notify: [] }, 'rule "r": `subject_regex` is not a valid regex'],
		["unknown delete", { name: "r", notify: [], delete: "shred" }, 'rule "r": `delete` must be "trash" or "expunge"'],
	];
	for (const [name, config, message] of cases) {
		it(name, () => {
			const issues: string[] = [];
			expect(parseRule(config, issues)).toBeNull();
			expect(issues).toEqual([message]);
		});
	}

	it("reports every problem of a rule", () => {
		const issues: string[] = [];
		expect(parseRule({ name: "r", from: "", subject_regex: "(" }, issues)).toBeNull();
		expect(issues).toEqual([
			'rule "r": `notify` must be a list of notifier names',
			'rule "r": `from` is empty (it would match everything; remove it instead)',
			'rule "r": `subject_regex` is not a valid regex',
		]);
	});
});
