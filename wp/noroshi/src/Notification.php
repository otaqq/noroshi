<?php
/**
 * What is sent to a notifier for one mail.
 *
 * @package Noroshi
 */

namespace Noroshi;

/**
 * The mail's subject, text body, addresses and date, and the rule that sent
 * it. Every text is made valid UTF-8.
 */
final class Notification {

	/**
	 * The subject.
	 *
	 * @var string
	 */
	public $title;

	/**
	 * The plain-text body.
	 *
	 * @var string
	 */
	public $body;

	/**
	 * The From address.
	 *
	 * @var string
	 */
	public $from;

	/**
	 * To and Cc addresses.
	 *
	 * @var list<string>
	 */
	public $to;

	/**
	 * RFC 3339 date, when known.
	 *
	 * @var string|null
	 */
	public $date;

	/**
	 * The rule that sent the mail to this notifier.
	 *
	 * @var string
	 */
	public $rule;

	/**
	 * The watched mailbox; null in the plugin.
	 *
	 * @var string|null
	 */
	public $mailbox;

	/**
	 * Constructor.
	 *
	 * @param string      $title   The subject.
	 * @param string      $body    The plain-text body.
	 * @param string      $from    The From address.
	 * @param string[]    $to      To and Cc addresses.
	 * @param string|null $date    RFC 3339 date, when known.
	 * @param string      $rule    The rule's name.
	 * @param string|null $mailbox The watched mailbox, if any.
	 */
	public function __construct( string $title, string $body, string $from, array $to, ?string $date, string $rule, ?string $mailbox = null ) {
		$this->title   = Text::clean( $title );
		$this->body    = Text::clean( $body );
		$this->from    = Text::clean( $from );
		$this->to      = array_values( array_map( array( Text::class, 'clean' ), $to ) );
		$this->date    = $date;
		$this->rule    = Text::clean( $rule );
		$this->mailbox = $mailbox;
	}
}
