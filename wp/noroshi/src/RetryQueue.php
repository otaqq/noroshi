<?php
/**
 * Sending failed notifications again.
 *
 * @package Noroshi
 */

namespace Noroshi;

/**
 * Notifications whose delivery failed with an error that may pass (timeout,
 * 408, 429, 5xx), kept in an option and sent again by WP-Cron after 1, 5 and
 * 25 minutes. At most 50 entries; the oldest is dropped. A notifier removed
 * from the settings drops its entries.
 */
final class RetryQueue {

	/**
	 * The option holding the entries (not autoloaded).
	 */
	public const OPTION = 'noroshi_retry_queue';

	/**
	 * The WP-Cron hook.
	 */
	public const HOOK = 'noroshi_retry';

	/**
	 * Seconds before each retry.
	 */
	public const DELAYS = array( 60, 300, 1500 );

	/**
	 * The most entries kept.
	 */
	public const MAX = 50;

	/**
	 * Lets WP-Cron run the queue.
	 *
	 * @return void
	 */
	public static function register(): void {
		add_action( self::HOOK, array( self::class, 'run' ) );
	}

	/**
	 * Queues a failed delivery for its first retry, if trying again may help.
	 *
	 * @param string       $notifier The notifier's name.
	 * @param Notification $n        The notification.
	 * @param SendResult   $result   How the delivery went.
	 * @param int          $now      The current Unix time.
	 * @return void
	 */
	public static function add( string $notifier, Notification $n, SendResult $result, int $now ): void {
		if ( $result->ok || ! $result->retryable ) {
			return;
		}
		$entries   = self::entries();
		$entries[] = array(
			'notifier'     => $notifier,
			'notification' => $n->to_array(),
			'attempt'      => 0,
			'due'          => $now + self::DELAYS[0],
		);
		self::save( array_slice( $entries, -self::MAX ) );
	}

	/**
	 * Sends the entries that are due; keeps those that fail again for the next retry.
	 *
	 * @param mixed $now The current Unix time; WP-Cron passes nothing.
	 * @return void
	 */
	public static function run( $now = null ): void {
		$now       = is_int( $now ) ? $now : time();
		$settings  = Settings::load();
		$sender    = Sender::wordpress();
		$remaining = array();
		foreach ( self::entries() as $entry ) {
			if ( $entry['due'] > $now ) {
				$remaining[] = $entry;
				continue;
			}
			$notifier = $settings->notifiers[ $entry['notifier'] ] ?? null;
			if ( null === $notifier ) {
				continue;
			}
			$result  = $sender->send( $notifier, Notification::from_array( $entry['notification'] ) );
			$attempt = $entry['attempt'] + 1;
			if ( ! $result->ok && $result->retryable && $attempt < count( self::DELAYS ) ) {
				$entry['attempt'] = $attempt;
				$entry['due']     = $now + self::DELAYS[ $attempt ];
				$remaining[]      = $entry;
			}
		}
		self::save( $remaining );
	}

	/**
	 * The queued entries, oldest first.
	 *
	 * @return list<array{notifier: string, notification: array<mixed>, attempt: int, due: int}>
	 */
	public static function entries(): array {
		$stored = get_option( self::OPTION, array() );
		$out    = array();
		foreach ( is_array( $stored ) ? $stored : array() as $entry ) {
			if ( is_array( $entry ) && is_string( $entry['notifier'] ?? null ) && is_array( $entry['notification'] ?? null )
				&& is_int( $entry['attempt'] ?? null ) && is_int( $entry['due'] ?? null ) ) {
				$out[] = array(
					'notifier'     => $entry['notifier'],
					'notification' => $entry['notification'],
					'attempt'      => $entry['attempt'],
					'due'          => $entry['due'],
				);
			}
		}
		return $out;
	}

	/**
	 * Stores the entries and schedules WP-Cron for the earliest one.
	 *
	 * @param list<array{notifier: string, notification: array<mixed>, attempt: int, due: int}> $entries The entries.
	 * @return void
	 */
	private static function save( array $entries ): void {
		if ( array() === $entries ) {
			delete_option( self::OPTION );
		} else {
			update_option( self::OPTION, $entries, false );
		}
		wp_clear_scheduled_hook( self::HOOK );
		if ( array() !== $entries ) {
			wp_schedule_single_event( min( array_column( $entries, 'due' ) ), self::HOOK );
		}
	}
}
