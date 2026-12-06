<?php
/**
 * The outcome of evaluating the rules for one mail.
 *
 * @package Noroshi
 */

namespace Noroshi;

/**
 * Which rules matched, which notifiers get the mail, and the delete action
 * (used by the IMAP watcher only; kept so the shared fixtures run in full).
 */
final class Decision {

	/**
	 * Names of the rules that matched, in order.
	 *
	 * @var list<string>
	 */
	public $rules = array();

	/**
	 * Notifier names, without duplicates, in first-seen order.
	 *
	 * @var list<string>
	 */
	public $notify = array();

	/**
	 * `trash`, `expunge` or null.
	 *
	 * @var string|null
	 */
	public $delete = null;
}
