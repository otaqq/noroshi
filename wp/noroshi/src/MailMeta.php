<?php
/**
 * The parts of a mail that rules look at.
 *
 * @package Noroshi
 */

namespace Noroshi;

/**
 * From, To/Cc and subject of one mail, and the mailbox it came from (only
 * the IMAP watcher has one).
 */
final class MailMeta {

	/**
	 * The From address.
	 *
	 * @var string
	 */
	public $from;

	/**
	 * All To and Cc addresses.
	 *
	 * @var list<string>
	 */
	public $to;

	/**
	 * The subject.
	 *
	 * @var string
	 */
	public $subject;

	/**
	 * The watched mailbox; null in the plugin.
	 *
	 * @var string|null
	 */
	public $mailbox;

	/**
	 * Constructor.
	 *
	 * @param string      $from    The From address.
	 * @param string[]    $to      All To and Cc addresses.
	 * @param string      $subject The subject.
	 * @param string|null $mailbox The watched mailbox, if any.
	 */
	public function __construct( string $from, array $to, string $subject, ?string $mailbox = null ) {
		$this->from    = $from;
		$this->to      = array_values( $to );
		$this->subject = $subject;
		$this->mailbox = $mailbox;
	}
}
