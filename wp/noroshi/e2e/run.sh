#!/usr/bin/env bash
# E2E on the wp-env tests site (http://localhost:8889): a password reset request
# makes WordPress call wp_mail() inside a real web request; noroshi must send the
# notification on shutdown to the receiver in e2e/receiver/.
set -euo pipefail
cd "$(dirname "$0")/.."

wp_env() { npx -y @wordpress/env "$@"; }
cli() { wp_env run tests-cli "$@"; }

cli wp option update noroshi_settings --format=json '{
  "notifier": [{"name": "e2e", "type": "webhook", "url": "http://localhost/wp-content/noroshi-e2e/hook.php"}],
  "rule": [{"name": "reset", "subject": "Password Reset", "notify": ["e2e"]}]
}'
wp_env run tests-wordpress rm -f /tmp/noroshi-e2e.jsonl

curl -fsS -o /dev/null -d 'user_login=admin&redirect_to=&wp-submit=Get+New+Password' \
  'http://localhost:8889/wp-login.php?action=lostpassword' || true

for _ in $(seq 1 20); do
  if received=$(wp_env run tests-wordpress cat /tmp/noroshi-e2e.jsonl 2>/dev/null) && [ -n "$received" ]; then
    break
  fi
  sleep 1
done

echo "received: ${received:-nothing}"
grep -q '"rule":"reset"' <<<"${received:-}"
grep -q 'Password Reset' <<<"${received:-}"
grep -q '"to":\["wordpress@example.com"\]' <<<"${received:-}"
echo "ok: the password reset mail was forwarded"
