/**
 * @noroshi/core: forward mail to Slack, Discord or any webhook by the rules of noroshi's
 * configuration, on any server-side JavaScript runtime (only the standard `fetch` is used).
 */
export { type Config, type NotifierConfig, type Notifier, type NotifierType, type ParsedConfig, PAYLOAD_TYPES, parseConfig, parseNotifier } from "./notifier.js";
export { ConfigError, type Message, type NotifyResult, notify } from "./notify.js";
export { type Notification, payload } from "./payload.js";
export { type Decision, type Mail, Rule, type RuleConfig, evaluate, parseRule } from "./rules.js";
export { type SendOptions, type SendResult, send } from "./send.js";
