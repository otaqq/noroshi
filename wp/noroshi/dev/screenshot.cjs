// WordPress.org screenshot of the settings page with example values, on wp-env (:8888).
// Run through `mise run wp-screenshot`, which provides playwright-core; CHROME is the browser to use.
const { chromium } = require('playwright-core');

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME || '/usr/bin/google-chrome-stable' });
  const page = await browser.newPage({ viewport: { width: 1280, height: 720 } });
  await page.goto('http://localhost:8888/wp-login.php');
  await page.fill('#user_login', 'admin');
  await page.fill('#user_pass', 'password');
  await page.click('#wp-submit');
  await page.waitForURL(/wp-admin/);
  await page.goto('http://localhost:8888/wp-admin/options-general.php?page=noroshi');
  await page.fill('#noroshi_urls', [
    'https://hooks.slack.com/services/T0000000/B0000000/XXXXXXXXXXXXXXXXXXXXXXXX',
    'https://discord.com/api/webhooks/000000000000000000/XXXXXXXXXXXXXXXXXXXX',
  ].join('\n'));
  await page.fill('#noroshi_words', 'Wordfence\nBackup failed');
  await Promise.all([page.waitForNavigation(), page.click('form:has(#noroshi_urls) [type=submit]')]);
  await page.screenshot({ path: process.argv[2] });
  await browser.close();
})();
