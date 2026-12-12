import { describe, expect, it } from "vitest";
import { type Notification, type Notifier, send } from "../src/index.ts";

const URL = "https://hooks.slack.com/services/T0/B0/secret";

const notification: Notification = { title: "Alert", body: "body", from: "wp@example.com", to: ["admin@example.com"], rule: "r" };

function notifier(over: Partial<Notifier> = {}): Notifier {
	return { name: "n", type: "slack", url: URL, headers: {}, ...over };
}

/** A fetch that records its calls and answers with `answer`, or throws it when it is an Error. */
function fake(answer: Response | Error) {
	const calls: Array<{ url: string; init: RequestInit }> = [];
	const fetch = async (url: string | URL | Request, init?: RequestInit) => {
		calls.push({ url: String(url), init: init ?? {} });
		if (answer instanceof Error) throw answer;
		return answer;
	};
	return { calls, fetch: fetch as typeof globalThis.fetch };
}

it("a 2xx answer is success", async () => {
	const f = fake(new Response(null, { status: 204 }));
	const result = await send(notifier(), notification, { fetch: f.fetch });

	expect(result).toEqual({ ok: true, retryable: false });
	expect(f.calls).toHaveLength(1);
	const { url, init } = f.calls[0]!;
	expect(url).toBe(URL);
	expect(init.method).toBe("POST");
	expect(init.headers).toEqual({ "Content-Type": "application/json" });
	expect(JSON.parse(String(init.body)).text).toBe("Alert");
	expect(init.signal).toBeInstanceOf(AbortSignal);
});

it("sends webhook headers", async () => {
	const f = fake(new Response("ok"));
	await send(notifier({ type: "webhook", headers: { Authorization: "Bearer t" } }), notification, { fetch: f.fetch });
	expect(f.calls[0]!.init.headers).toEqual({ "Content-Type": "application/json", Authorization: "Bearer t" });
});

describe("failed statuses and whether to retry", () => {
	for (const [status, retryable] of [[400, false], [404, false], [408, true], [429, true], [500, true], [503, true]] as const) {
		it(`HTTP ${status}`, async () => {
			const f = fake(new Response(" no_service ", { status, headers: { "Retry-After": "30" } }));
			const result = await send(notifier(), notification, { fetch: f.fetch });
			expect(result).toEqual({ ok: false, error: `HTTP ${status}: no_service`, retryable, retryAfter: 30 });
		});
	}
});

it("Retry-After as a date is left out", async () => {
	const f = fake(new Response("", { status: 503, headers: { "Retry-After": "Wed, 21 Oct 2026 07:28:00 GMT" } }));
	expect(await send(notifier(), notification, { fetch: f.fetch })).toEqual({ ok: false, error: "HTTP 503", retryable: true });
});

it("cuts a long error body and leaves out an empty one", async () => {
	const long = await send(notifier(), notification, { fetch: fake(new Response("e".repeat(1000), { status: 500 })).fetch });
	expect(long.error).toBe(`HTTP 500: ${"e".repeat(299)}…`);
	const empty = await send(notifier(), notification, { fetch: fake(new Response("", { status: 500 })).fetch });
	expect(empty.error).toBe("HTTP 500");
});

it("a transport error is retryable and never shows the URL", async () => {
	const result = await send(notifier(), notification, { fetch: fake(new TypeError(`fetch failed: ${URL}`)).fetch });
	expect(result).toEqual({ ok: false, error: "request failed: fetch failed: [url]", retryable: true });
});

it("a timeout is a transport error", async () => {
	const hang = (async (_url: unknown, init?: RequestInit) =>
		new Promise((_resolve, reject) => init?.signal?.addEventListener("abort", () => reject(init.signal?.reason)))) as typeof fetch;
	const result = await send(notifier(), notification, { fetch: hang, timeoutMs: 10 });
	expect(result.ok).toBe(false);
	expect(result.retryable).toBe(true);
	expect(result.error).toMatch(/^request failed: /);
});

it("an error body that echoes the URL does not show it", async () => {
	const result = await send(notifier(), notification, { fetch: fake(new Response(`no webhook at ${URL}`, { status: 404 })).fetch });
	expect(result.error).toBe("HTTP 404: no webhook at [url]");
});
