import { expect, it } from "vitest";
import { clean, isBlank, trimEnd, truncate } from "../src/text.ts";

it("truncate counts UTF-16 units and marks the cut", () => {
	expect(truncate("abc", 3)).toBe("abc");
	expect(truncate("abcd", 3)).toBe("ab…");
	expect(truncate("不正ログイン", 4)).toBe("不正ロ…");
	// 😀 is two UTF-16 units: it does not fit in the 2 units left before "…".
	expect(truncate("a😀b", 3)).toBe("a…");
	expect(truncate("abc", 0)).toBe("");
	expect(truncate("x".repeat(10000), 3000).length).toBeLessThanOrEqual(3000);
});

it("trims trailing Unicode whitespace", () => {
	expect(trimEnd("a\n b\u3000\n\t \u00a0\u0085")).toBe("a\n b");
	// U+FEFF is not White_Space in Unicode, though JavaScript's \s takes it.
	expect(trimEnd("a\ufeff")).toBe("a\ufeff");
	expect(isBlank(" \u3000\n")).toBe(true);
	expect(isBlank(" x ")).toBe(false);
});

it("replaces lone surrogates instead of dropping them", () => {
	expect(clean("a\ud800b")).toBe("a\ufffdb");
	expect(clean("ok")).toBe("ok");
});
