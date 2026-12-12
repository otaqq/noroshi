/**
 * Delivery: one POST per notifier with the standard `fetch` (docs/notifiers.md, "Delivery").
 * It makes one attempt; whether and when to retry is up to the caller, from `retryable` and
 * `retryAfter`.
 */
import type { Notifier } from "./notifier.ts";
import { type Notification, payload } from "./payload.ts";
import { clean, truncate } from "./text.ts";

/** The outcome of one attempt. */
export interface SendResult {
	ok: boolean;
	/** Why it failed: the status and the start of the answer, or the transport error. Never the URL. */
	error?: string;
	/** Whether a later attempt may succeed: 408, 429, 5xx and transport errors. */
	retryable: boolean;
	/** The answer's `Retry-After`, when it is in seconds. */
	retryAfter?: number;
}

export interface SendOptions {
	/** The fetch to use, such as EmDash's `ctx.http.fetch`. Default: the global `fetch`. */
	fetch?: typeof fetch;
	/** Default 5000. */
	timeoutMs?: number;
}

const ERROR_BODY_LIMIT = 300;

/** Sends `notification` to `notifier` once. Never throws. */
export async function send(notifier: Notifier, notification: Notification, options: SendOptions = {}): Promise<SendResult> {
	const fetcher = options.fetch ?? fetch;
	const hide = (text: string) => text.replaceAll(notifier.url, "[url]");
	let res: Response;
	try {
		res = await fetcher(notifier.url, {
			method: "POST",
			headers: { "Content-Type": "application/json", ...notifier.headers },
			body: JSON.stringify(payload(notifier.type, notification)),
			signal: AbortSignal.timeout(options.timeoutMs ?? 5000),
		});
	} catch (e) {
		return { ok: false, error: `request failed: ${hide(e instanceof Error ? e.message : String(e))}`, retryable: true };
	}

	const status = res.status;
	if (status >= 200 && status < 300) {
		await res.body?.cancel();
		return { ok: true, retryable: false };
	}
	const body = truncate(clean(await res.text().catch(() => "")).trim(), ERROR_BODY_LIMIT);
	const retryAfter = res.headers.get("retry-after")?.trim();
	return {
		ok: false,
		error: hide(`HTTP ${status}${body === "" ? "" : `: ${body}`}`),
		retryable: status === 408 || status === 429 || status >= 500,
		...(retryAfter !== undefined && /^\d+$/.test(retryAfter) ? { retryAfter: Number(retryAfter) } : {}),
	};
}
