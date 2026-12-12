/**
 * Reads the shared fixtures in the repository's `fixtures/` directory.
 */
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const root = join(import.meta.dirname, "..", "..", "..", "fixtures");

/** Every `*.json` file of one fixture directory, parsed, with its file name. */
export function fixtures<T>(dir: string): Array<{ file: string; fixture: T }> {
	const path = join(root, dir);
	const files = readdirSync(path).filter((f) => f.endsWith(".json"));
	if (files.length === 0) throw new Error(`no fixtures in ${path}`);
	return files.map((file) => ({ file, fixture: JSON.parse(readFileSync(join(path, file), "utf8")) as T }));
}

/** A fixture string: as written, or `{"repeat": s, "times": n}`. */
export type FixtureText = string | { repeat: string; times: number };

export function text(v: FixtureText): string {
	return typeof v === "string" ? v : v.repeat.repeat(v.times);
}
