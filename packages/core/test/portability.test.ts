import { expect, it } from "vitest";
it("the library itself uses no Node.js modules", async () => {
	const { readdirSync, readFileSync } = await import("node:fs");
	const dir = new URL("../src/", import.meta.url);
	for (const file of readdirSync(dir)) {
		expect(readFileSync(new URL(file, dir), "utf8"), file).not.toMatch(/from "node:/);
	}
});
