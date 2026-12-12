// Takes the registry screenshot of the settings page on a local EmDash dev site with the plugin installed:
//   node dev/screenshot.cjs <output.png> [site URL, default http://127.0.0.1:4321]
// Signs in through the dev bypass, saves made-up webhook URLs and words, takes the shot, then clears them.
// Chrome comes from CHROME (default /usr/bin/google-chrome-stable).
const { chromium } = require("playwright-core");

(async () => {
	const out = process.argv[2];
	const site = process.argv[3] ?? "http://127.0.0.1:4321";
	const browser = await chromium.launch({ executablePath: process.env.CHROME ?? "/usr/bin/google-chrome-stable" });
	const page = await browser.newPage({ viewport: { width: 1280, height: 720 } });
	await page.goto(`${site}/_emdash/api/setup/dev-bypass?redirect=/_emdash/admin/plugins/noroshi/settings`);
	const urls = page.getByLabel("Webhook URLs");
	await urls.waitFor({ timeout: 90000 });
	// The first visit greets the new dev admin
	await page.getByRole("button", { name: "Close" }).click({ timeout: 3000 }).catch(() => {});

	await urls.fill(
		"https://hooks.slack.com/services/T0000000/B0000000/XXXXXXXXXXXXXXXXXXXXXXXX\nhttps://discord.com/api/webhooks/000000000000000000/XXXXXXXXXXXXXXXXXXXX",
	);
	await page.getByLabel("Subject contains").fill("New contact form entry\nBackup failed");
	await page.getByRole("button", { name: "Save" }).click();
	await page.getByText("Settings saved.").waitFor();
	await page.screenshot({ path: out });

	await urls.fill("");
	await page.getByLabel("Subject contains").fill("");
	await page.getByRole("button", { name: "Save" }).click();
	await browser.close();
})();
