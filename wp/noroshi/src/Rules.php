<?php
/**
 * Evaluating the rules for a mail.
 *
 * @package Noroshi
 */

namespace Noroshi;

/**
 * Rules are evaluated in order. The first match decides, unless it sets
 * `continue`: then later rules are evaluated too and their notifiers merged.
 * No match: nothing is notified.
 */
final class Rules {

	/**
	 * Evaluates `$rules` for `$mail`.
	 *
	 * @param Rule[]   $rules The rules, in configuration order.
	 * @param MailMeta $mail  The mail.
	 * @return Decision
	 */
	public static function evaluate( array $rules, MailMeta $mail ): Decision {
		$decision = new Decision();
		foreach ( $rules as $rule ) {
			if ( ! $rule->matches( $mail ) ) {
				continue;
			}
			$decision->rules[] = $rule->name;
			foreach ( $rule->notify as $notifier ) {
				if ( ! in_array( $notifier, $decision->notify, true ) ) {
					$decision->notify[] = $notifier;
				}
			}
			if ( null !== $rule->delete && 'expunge' !== $decision->delete ) {
				$decision->delete = $rule->delete;
			}
			if ( ! $rule->continue ) {
				break;
			}
		}
		return $decision;
	}
}
