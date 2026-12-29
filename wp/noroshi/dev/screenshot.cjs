// WordPress.org screenshot of the settings page with example values, on wp-env (:8888).
// Run through `mise run wp-screenshot`, which provides playwright-core; CHROME is the browser to use.
const { chromium } = require('playwright-core');

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME || '/usr/bin/google-chrome-stable' });
  const page = await browser.newPage({ viewport: { width: 1280, height: 1000 } });
  await page.goto('http://localhost:8888/wp-login.php');
  await page.fill('#user_login', 'admin');
  await page.fill('#user_pass', 'password');
  await page.click('#wp-submit');
  await page.waitForURL(/wp-admin/);
  await page.goto('http://localhost:8888/wp-admin/options-general.php?page=noroshi');
  const webhooks = [
    ['ops-slack', 'https://hooks.slack.com/services/T0000000/B0000000/XXXXXXXXXXXXXXXXXXXXXXXX'],
    ['ops-discord', 'https://discord.com/api/webhooks/000000000000000000/XXXXXXXXXXXXXXXXXXXX'],
  ];
  const rules = [
    ['Wordfence\nBackup failed', [0, 1]],
    ['Contact form', [1]],
  ];
  const row = async (list, i) => {
    const found = page.locator(`#noroshi-${list} .noroshi-row`).nth(i);
    if (!(await found.count())) await page.click(`#noroshi-${list}-add`);
    return found;
  };
  for (const [i, [name, url]] of webhooks.entries()) {
    const fields = (await row('webhooks', i)).locator('input');
    await fields.nth(0).fill(name);
    await fields.nth(1).fill(url);
  }
  for (const [i, [subject, chosen]] of rules.entries()) {
    const rule = await row('rules', i);
    await rule.locator('textarea').fill(subject);
    for (const w of webhooks.keys()) await rule.locator('[type=checkbox]').nth(w).setChecked(chosen.includes(w));
  }
  await Promise.all([page.waitForNavigation(), page.click('form:has(#noroshi-rules) [type=submit]')]);
  // The admin fades from one page to the next
  await page.waitForTimeout(1000);
  await page.screenshot({ path: process.argv[2] });
  await browser.close();
})();
