<?php
/**
 * The outcome of one delivery attempt.
 *
 * @package Noroshi
 */

namespace Noroshi;

/**
 * Success, or the error with whether trying again may help. The error never
 * contains the notifier's URL, which is the secret of most chat webhooks.
 */
final class SendResult {

	/**
	 * Whether the notifier accepted the notification (any 2xx).
	 *
	 * @var bool
	 */
	public $ok;

	/**
	 * What went wrong; null on success.
	 *
	 * @var string|null
	 */
	public $error;

	/**
	 * True for 408, 429, 5xx and transport errors, which may go away by themselves.
	 *
	 * @var bool
	 */
	public $retryable;

	/**
	 * The server's `Retry-After` in seconds, when it sent one.
	 *
	 * @var int|null
	 */
	public $retry_after;

	/**
	 * Constructor.
	 *
	 * @param bool        $ok          Whether it was delivered.
	 * @param string|null $error       What went wrong.
	 * @param bool        $retryable   Whether trying again may help.
	 * @param int|null    $retry_after The server's `Retry-After`, in seconds.
	 */
	public function __construct( bool $ok, ?string $error = null, bool $retryable = false, ?int $retry_after = null ) {
		$this->ok          = $ok;
		$this->error       = $error;
		$this->retryable   = $retryable;
		$this->retry_after = $retry_after;
	}
}
