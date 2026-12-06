<?php
/**
 * Failed notifications are sent again by WP-Cron after 1, 5 and 25 minutes.
 *
 * @package Noroshi
 */

namespace Noroshi\Tests\WordPress;

use Noroshi\Notification;
use Noroshi\Plugin;
use Noroshi\RetryQueue;
use Noroshi\SendResult;
use Noroshi\Settings;
use WP_UnitTestCase;

final class RetryQueueTest extends WP_UnitTestCase {

	private const NOW = 1700000000;

	/**
	 * The HTTP status the fake notifier answers.
	 *
	 * @var int
	 */
	private $status = 500;

	/**
	 * How many requests reached the HTTP API.
	 *
	 * @var int
	 */
	private $requests = 0;

	public function set_up(): void {
		parent::set_up();
		Plugin::collector()->flush();
		delete_option( RetryQueue::OPTION );
		wp_clear_scheduled_hook( RetryQueue::HOOK );
		update_option(
			Settings::OPTION,
			array(
				'notifier' => array(
					array(
						'name' => 'hook',
						'type' => 'webhook',
						'url'  => 'https://hooks.example.com/hook',
					),
				),
				'rule'     => array(
					array(
						'name'   => 'all',
						'notify' => array( 'hook' ),
					),
				),
			)
		);
		add_filter(
			'pre_http_request',
			function () {
				++$this->requests;
				return array(
					'headers'  => array(),
					'body'     => '',
					'response' => array(
						'code'    => $this->status,
						'message' => '',
					),
					'cookies'  => array(),
				);
			}
		);
	}

	private function notification( string $title = 'alert' ): Notification {
		return new Notification( $title, 'Body', 'a@example.org', array( 'b@example.org' ), '2026-12-06T10:00:00+09:00', 'all' );
	}

	public function test_a_retryable_failure_is_queued_and_scheduled_after_1_minute(): void {
		RetryQueue::add( 'hook', $this->notification(), new SendResult( false, 'HTTP 500', true ), self::NOW );

		$entries = RetryQueue::entries();
		$this->assertCount( 1, $entries );
		$this->assertSame( 'hook', $entries[0]['notifier'] );
		$this->assertSame( self::NOW + 60, $entries[0]['due'] );
		$this->assertSame( self::NOW + 60, wp_next_scheduled( RetryQueue::HOOK ) );
	}

	public function test_a_permanent_failure_is_not_queued(): void {
		RetryQueue::add( 'hook', $this->notification(), new SendResult( false, 'HTTP 404', false ), self::NOW );
		$this->assertSame( array(), RetryQueue::entries() );
		$this->assertFalse( wp_next_scheduled( RetryQueue::HOOK ) );
	}

	public function test_failures_on_shutdown_go_to_the_queue(): void {
		wp_mail( 'admin@example.org', 'alert', 'Body' );
		Plugin::collector()->flush();
		$this->assertCount( 1, RetryQueue::entries() );
	}

	public function test_retried_after_1_5_and_25_minutes_then_dropped(): void {
		RetryQueue::add( 'hook', $this->notification(), new SendResult( false, 'HTTP 500', true ), self::NOW );

		RetryQueue::run( self::NOW + 59 );
		$this->assertSame( 0, $this->requests, 'not due yet' );

		RetryQueue::run( self::NOW + 60 );
		$this->assertSame( 1, $this->requests );
		$this->assertSame( self::NOW + 60 + 300, RetryQueue::entries()[0]['due'] );

		RetryQueue::run( self::NOW + 360 );
		$this->assertSame( self::NOW + 360 + 1500, RetryQueue::entries()[0]['due'] );
		$this->assertSame( self::NOW + 360 + 1500, wp_next_scheduled( RetryQueue::HOOK ) );

		RetryQueue::run( self::NOW + 1860 );
		$this->assertSame( 3, $this->requests );
		$this->assertSame( array(), RetryQueue::entries(), 'given up after the third retry' );
		$this->assertFalse( wp_next_scheduled( RetryQueue::HOOK ) );
	}

	public function test_a_successful_retry_is_removed_with_its_notification_intact(): void {
		$sent = array();
		add_filter(
			'pre_http_request',
			static function ( $pre, array $args ) use ( &$sent ) {
				$sent[] = json_decode( is_string( $args['body'] ?? null ) ? $args['body'] : '', true );
				return $pre;
			},
			20,
			2
		);
		RetryQueue::add( 'hook', $this->notification( 'Wordfence' ), new SendResult( false, 'HTTP 500', true ), self::NOW );
		$this->status = 200;

		RetryQueue::run( self::NOW + 60 );

		$this->assertSame( array(), RetryQueue::entries() );
		$this->assertIsArray( $sent[0] );
		$this->assertSame( 'Wordfence', $sent[0]['title'] );
		$this->assertSame( array( 'b@example.org' ), $sent[0]['to'] );
		$this->assertSame( 'all', $sent[0]['rule'] );
		$this->assertSame( '2026-12-06T10:00:00+09:00', $sent[0]['date'] );
	}

	public function test_a_removed_notifier_drops_its_entries(): void {
		RetryQueue::add( 'gone', $this->notification(), new SendResult( false, 'HTTP 500', true ), self::NOW );
		RetryQueue::run( self::NOW + 60 );
		$this->assertSame( 0, $this->requests );
		$this->assertSame( array(), RetryQueue::entries() );
	}

	public function test_at_most_50_entries_and_the_oldest_is_dropped(): void {
		for ( $i = 0; $i < 51; $i++ ) {
			RetryQueue::add( 'hook', $this->notification( "n$i" ), new SendResult( false, 'HTTP 500', true ), self::NOW );
		}
		$entries = RetryQueue::entries();
		$this->assertCount( 50, $entries );
		$this->assertSame( 'n1', $entries[0]['notification']['title'] );
	}

	public function test_the_cron_hook_runs_the_queue(): void {
		$this->assertSame( 10, has_action( RetryQueue::HOOK, array( RetryQueue::class, 'run' ) ) );
	}
}
