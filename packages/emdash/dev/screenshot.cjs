// Takes the registry screenshot of the settings page on a local EmDash dev site with the plugin installed:
//   node dev/screenshot.cjs <output.png> [site URL, default http://127.0.0.1:4321]
// Signs in through the dev bypass, saves made-up webhooks and rules, takes the shot, then clears them.
// Chrome comes from CHROME (default /usr/bin/google-chrome-stable).
const { chromium } = require("playwright-core");

(async () => {
	const out = process.argv[2];
	const site = process.argv[3] ?? "http://127.0.0.1:4321";
	const browser = await chromium.launch({ executablePath: process.env.CHROME ?? "/usr/bin/google-chrome-stable" });
	const page = await browser.newPage({ viewport: { width: 1280, height: 1290 } });
	await page.goto(`${site}/_emdash/api/setup/dev-bypass?redirect=/_emdash/admin/plugins/noroshi/settings`);
	await page.getByLabel("Webhook 1: URL").waitFor({ timeout: 90000 });
	// The first visit greets the new dev admin
	await page.getByRole("button", { name: "Close" }).click({ timeout: 3000 }).catch(() => {});

	const webhooks = [
		["ops-slack", "https://hooks.slack.com/services/T0000000/B0000000/XXXXXXXXXXXXXXXXXXXXXXXX"],
		["ops-discord", "https://discord.com/api/webhooks/000000000000000000/XXXXXXXXXXXXXXXXXXXX"],
	];
	const rules = [
		["New contact form entry", [1]],
		["Backup failed\nLogin lockdown", [0, 1]],
	];
	const answered = () => page.waitForResponse((r) => r.request().method() === "POST" && r.url().includes("noroshi"));
	const press = async (name) => {
		await Promise.all([answered(), page.getByRole("button", { name, exact: true }).click()]);
		await page.waitForTimeout(500);
	};
	for (const [i, [name, url]] of webhooks.entries()) {
		if (i > 0) await press("+ Add webhook");
		await page.getByLabel(`Webhook ${i + 1}: name`).fill(name);
		await page.getByLabel(`Webhook ${i + 1}: URL`).fill(url);
	}
	for (const [i, [subject, chosen]] of rules.entries()) {
		if (i > 0) await press("+ Add rule");
		await page.getByLabel(`Rule ${i + 1}: subject`).fill(subject);
		for (const w of webhooks.keys()) await page.getByLabel(`Rule ${i + 1}: send to webhook ${w + 1}`).setChecked(chosen.includes(w));
	}
	await press("Save");
	await page.screenshot({ path: out });

	for (const i of [...rules.keys()].reverse()) await press(`− Remove rule ${i + 1}`);
	for (const i of [...webhooks.keys()].reverse()) await press(`− Remove webhook ${i + 1}`);
	await press("Save");
	await browser.close();
})();
