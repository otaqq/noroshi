<?php
/**
 * Notifications are posted only to URLs that WordPress considers safe.
 *
 * @package Noroshi
 */

namespace Noroshi\Tests\WordPress;

use Noroshi\Notification;
use Noroshi\Notifier;
use Noroshi\Issues;
use Noroshi\Sender;
use WP_UnitTestCase;

final class SafeRequestTest extends WP_UnitTestCase {

	private function send( string $url ): \Noroshi\SendResult {
		$notifier = Notifier::from_array(
			array(
				'name' => 'n',
				'type' => 'webhook',
				'url'  => $url,
			),
			new Issues()
		);
		$this->assertNotNull( $notifier );
		return Sender::wordpress()->send( $notifier, new Notification( 'alert', 'Body', '', array(), null, 'all' ) );
	}

	public function test_requests_reject_unsafe_urls(): void {
		$args = null;
		add_filter(
			'pre_http_request',
			static function ( $pre, array $a ) use ( &$args ) {
				$args = $a;
				return array(
					'headers'  => array(),
					'body'     => '',
					'response' => array(
						'code'    => 200,
						'message' => '',
					),
					'cookies'  => array(),
				);
			},
			10,
			2
		);
		$this->assertTrue( $this->send( 'https://hooks.example.com/hook' )->ok );
		$this->assertIsArray( $args );
		$this->assertTrue( $args['reject_unsafe_urls'] );
	}

	public function test_a_private_address_is_not_requested(): void {
		$result = $this->send( 'http://10.0.0.1/hook' );
		$this->assertFalse( $result->ok );
		$this->assertStringContainsString( 'request failed', (string) $result->error );
	}
}
