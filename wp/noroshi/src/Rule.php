<?php
/**
 * One rule of the configuration (docs/config.md, `rule`).
 *
 * @package Noroshi
 */

namespace Noroshi;

/**
 * A validated rule: conditions that must all match (AND), the notifiers to
 * call, and whether evaluation continues with the next rule.
 */
final class Rule {

	/**
	 * The rule's name.
	 *
	 * @var string
	 */
	public $name;

	/**
	 * Restricts the rule to one watched mailbox (watcher only).
	 *
	 * @var string|null
	 */
	public $mailbox;

	/**
	 * Lowercased substring of the From address.
	 *
	 * @var string|null
	 */
	public $from;

	/**
	 * Lowercased substring of any To/Cc address.
	 *
	 * @var string|null
	 */
	public $to;

	/**
	 * Lowercased substring of the subject; unused when there is a regex.
	 *
	 * @var string|null
	 */
	public $subject;

	/**
	 * PCRE pattern built from `subject_regex`, delimiters and flags included.
	 *
	 * @var string|null
	 */
	public $subject_regex;

	/**
	 * Notifier names; empty means drop the mail.
	 *
	 * @var list<string>
	 */
	public $notify;

	/**
	 * Whether later rules are evaluated after a match.
	 *
	 * @var bool
	 */
	public $continue;

	/**
	 * `trash`, `expunge` or null (watcher only).
	 *
	 * @var string|null
	 */
	public $delete;

	/**
	 * Builds a rule from its configured fields, as in docs/config.md.
	 *
	 * @param array<mixed> $config The rule's fields.
	 * @param Issues       $issues Where problems are recorded.
	 * @return self|null Null when a field is missing or invalid.
	 */
	public static function from_array( array $config, Issues $issues ): ?self {
		if ( ! isset( $config['name'] ) || ! is_string( $config['name'] ) || '' === $config['name'] ) {
			$issues->add( 'rule: `name` is required' );
			return null;
		}
		$rule   = new self();
		$ctx    = sprintf( 'rule "%s"', $config['name'] );
		$before = count( $issues->all() );

		$rule->name = $config['name'];

		$notify = $config['notify'] ?? null;
		if ( is_array( $notify ) && array_values( $notify ) === $notify && array_filter( $notify, 'is_string' ) === $notify ) {
			$rule->notify = $notify;
		} else {
			$issues->add( "$ctx: `notify` must be a list of notifier names" );
		}

		$rule->mailbox = self::optional_string( $config, 'mailbox', $ctx, $issues );
		$rule->from    = self::condition( $config, 'from', $ctx, $issues );
		$rule->to      = self::condition( $config, 'to', $ctx, $issues );
		$rule->subject = self::condition( $config, 'subject', $ctx, $issues );

		$pattern = self::optional_string( $config, 'subject_regex', $ctx, $issues );
		if ( null !== $pattern ) {
			$rule->subject_regex = self::pcre( $pattern );
			if ( ! self::is_valid_pcre( $rule->subject_regex ) ) {
				$issues->add( "$ctx: `subject_regex` is not a valid regex" );
			}
		}

		$rule->continue = ! empty( $config['continue'] );

		$delete = $config['delete'] ?? null;
		if ( null === $delete || 'trash' === $delete || 'expunge' === $delete ) {
			$rule->delete = $delete;
		} else {
			$issues->add( "$ctx: `delete` must be \"trash\" or \"expunge\"" );
		}

		return count( $issues->all() ) === $before ? $rule : null;
	}

	/**
	 * True when every condition the rule sets matches. No conditions: true.
	 *
	 * @param MailMeta $mail The mail.
	 * @return bool
	 */
	public function matches( MailMeta $mail ): bool {
		if ( null !== $this->mailbox && $mail->mailbox !== $this->mailbox ) {
			return false;
		}
		if ( null !== $this->from && ! self::contains( $mail->from, $this->from ) ) {
			return false;
		}
		if ( null !== $this->to ) {
			$needle = $this->to;
			$any    = array_filter(
				$mail->to,
				static function ( string $address ) use ( $needle ): bool {
					return self::contains( $address, $needle );
				}
			);
			if ( ! $any ) {
				return false;
			}
		}
		if ( null !== $this->subject_regex ) {
			return 1 === preg_match( $this->subject_regex, $mail->subject );
		}
		if ( null !== $this->subject ) {
			return self::contains( $mail->subject, $this->subject );
		}
		return true;
	}

	/**
	 * A text condition, lowercased. Empty is an error: it would match everything.
	 *
	 * @param array<mixed> $config The rule's fields.
	 * @param string       $field  The condition's name.
	 * @param string       $ctx    The rule, for messages.
	 * @param Issues       $issues Where problems are recorded.
	 * @return string|null
	 */
	private static function condition( array $config, string $field, string $ctx, Issues $issues ): ?string {
		$value = self::optional_string( $config, $field, $ctx, $issues );
		if ( '' === $value ) {
			$issues->add( "$ctx: `$field` is empty (it would match everything; remove it instead)" );
		}
		return null === $value ? null : self::lower( $value );
	}

	/**
	 * A field that is absent, null or a string.
	 *
	 * @param array<mixed> $config The rule's fields.
	 * @param string       $field  The field's name.
	 * @param string       $ctx    The rule, for messages.
	 * @param Issues       $issues Where problems are recorded.
	 * @return string|null
	 */
	private static function optional_string( array $config, string $field, string $ctx, Issues $issues ): ?string {
		$value = $config[ $field ] ?? null;
		if ( null === $value || is_string( $value ) ) {
			return $value;
		}
		$issues->add( "$ctx: `$field` must be a string" );
		return null;
	}

	/**
	 * Case-insensitive substring test; `$needle` is already lowercased.
	 *
	 * @param string $haystack The text to search.
	 * @param string $needle   The lowercased text to find.
	 * @return bool
	 */
	private static function contains( string $haystack, string $needle ): bool {
		return false !== strpos( self::lower( $haystack ), $needle );
	}

	/**
	 * Lowercases Unicode text where mbstring is available, ASCII otherwise.
	 *
	 * @param string $text The text.
	 * @return string
	 */
	private static function lower( string $text ): string {
		return function_exists( 'mb_strtolower' ) ? mb_strtolower( $text, 'UTF-8' ) : strtolower( $text );
	}

	/**
	 * Wraps a pattern as written in the configuration for preg_match: UTF-8
	 * characters rather than bytes, and Unicode classes (\w, \d, \b) as in
	 * the watcher. An unescaped `/` is escaped for the delimiter.
	 *
	 * @param string $pattern The pattern.
	 * @return string
	 */
	private static function pcre( string $pattern ): string {
		return '/(*UCP)' . (string) preg_replace( '#(?<!\\\\)((?:\\\\\\\\)*)/#', '$1\\/', $pattern ) . '/u';
	}

	/**
	 * Whether PCRE compiles the pattern, without letting its warning out.
	 *
	 * @param string $pcre The pattern with delimiters.
	 * @return bool
	 */
	private static function is_valid_pcre( string $pcre ): bool {
		// phpcs:ignore WordPress.PHP.DevelopmentFunctions.error_log_set_error_handler -- restored right below; preg_match warns on a bad pattern.
		set_error_handler(
			static function (): bool {
				return true;
			}
		);
		try {
			return false !== preg_match( $pcre, '' );
		} finally {
			restore_error_handler();
		}
	}
}
