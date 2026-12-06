<?php
/**
 * Mail sent with wp_mail() is matched against the rules and sent on shutdown.
 *
 * @package Noroshi
 */

namespace Noroshi\Tests\WordPress;

use Noroshi\Plugin;
use Noroshi\Settings;
use WP_UnitTestCase;

final class CollectorTest extends WP_UnitTestCase {

	/**
	 * The JSON bodies that reached the HTTP API, by URL.
	 *
	 * @var array<string, mixed>
	 */
	private $bodies = array();

	public function set_up(): void {
		parent::set_up();
		Plugin::collector()->flush();
		update_option(
			Settings::OPTION,
			array(
				'notifier' => array(
					array(
						'name' => 'hook',
						'type' => 'webhook',
						'url'  => 'https://hooks.example.com/hook',
					),
					array(
						'name' => 'slack',
						'type' => 'slack',
						'url'  => 'https://hooks.example.com/slack',
					),
				),
				'rule'     => array(
					array(
						'name'     => 'alert',
						'subject'  => 'alert',
						'notify'   => array( 'hook' ),
						'continue' => true,
					),
					array(
						'name'    => 'wordfence',
						'subject' => 'wordfence',
						'notify'  => array( 'hook', 'slack' ),
					),
				),
			)
		);
		add_filter(
			'pre_http_request',
			function ( $pre, array $args, string $url ) {
				$this->bodies[ $url ] = json_decode( is_string( $args['body'] ?? null ) ? $args['body'] : '', true );
				return array(
					'headers'  => array(),
					'body'     => 'ok',
					'response' => array(
						'code'    => 200,
						'message' => 'OK',
					),
					'cookies'  => array(),
				);
			},
			10,
			3
		);
	}

	/**
	 * The JSON body sent to `$url`.
	 *
	 * @param string $url The notifier URL.
	 * @return array<mixed>
	 */
	private function body( string $url ): array {
		$body = $this->bodies[ $url ] ?? null;
		$this->assertIsArray( $body );
		return $body;
	}

	public function test_matched_mail_is_sent_on_shutdown_and_the_mail_itself_is_unchanged(): void {
		$this->assertTrue( wp_mail( 'admin@example.org', 'Wordfence alert', "Line 1\r\nLine 2", array( 'Cc: ops@example.org' ) ) );
		$mailer = tests_retrieve_phpmailer_instance();
		$this->assertNotFalse( $mailer );
		$sent = $mailer->get_sent();
		$this->assertSame( 'Wordfence alert', $sent->subject ?? null );
		$this->assertSame( array(), $this->bodies, 'nothing is sent inside the request' );
		$this->assertSame( PHP_INT_MAX, has_action( 'shutdown', array( Plugin::collector(), 'on_shutdown' ) ) );

		Plugin::collector()->flush();

		$this->assertSame( array( 'https://hooks.example.com/hook', 'https://hooks.example.com/slack' ), array_keys( $this->bodies ) );
		$hook = $this->body( 'https://hooks.example.com/hook' );
		$this->assertSame( 'Wordfence alert', $hook['title'] );
		$this->assertSame( "Line 1\nLine 2", $hook['body'] );
		$this->assertSame( 'wordpress@example.org', $hook['from'] );
		$this->assertSame( array( 'admin@example.org', 'ops@example.org' ), $hook['to'] );
		$this->assertSame( 'alert', $hook['rule'], 'the first matching rule that lists the notifier' );
		$this->assertIsString( $hook['date'] );
		$this->assertMatchesRegularExpression( '/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}[+-]\d{2}:\d{2}$/', $hook['date'] );
	}

	public function test_html_mail_is_converted_and_the_from_header_and_filter_apply(): void {
		add_filter(
			'wp_mail_from',
			static function ( string $from ): string {
				return 'filtered-' . $from;
			}
		);
		wp_mail( 'admin@example.org', 'alert', '<p>Hello &amp; <b>bye</b></p>', array( 'From: Site <site@example.org>', 'Content-Type: text/html; charset=UTF-8' ) );
		Plugin::collector()->flush();

		$hook = $this->body( 'https://hooks.example.com/hook' );
		$this->assertSame( 'Hello & bye', $hook['body'] );
		$this->assertSame( 'filtered-site@example.org', $hook['from'] );
	}

	public function test_the_content_type_filter_marks_html(): void {
		$html = static function (): string {
			return 'text/html';
		};
		add_filter( 'wp_mail_content_type', $html );
		wp_mail( 'admin@example.org', 'alert', '<p>Hi</p>' );
		remove_filter( 'wp_mail_content_type', $html );
		Plugin::collector()->flush();

		$this->assertSame( 'Hi', $this->body( 'https://hooks.example.com/hook' )['body'] );
	}

	public function test_unmatched_mail_sends_nothing(): void {
		wp_mail( 'admin@example.org', 'Newsletter', 'Body' );
		$this->assertSame( array(), Plugin::collector()->flush() );
		$this->assertSame( array(), $this->bodies );
	}

	public function test_without_settings_nothing_happens(): void {
		delete_option( Settings::OPTION );
		$this->assertTrue( wp_mail( 'admin@example.org', 'alert', 'Body' ) );
		$this->assertSame( array(), Plugin::collector()->flush() );
	}

	public function test_failures_are_returned(): void {
		add_filter(
			'pre_http_request',
			static function () {
				return new \WP_Error( 'http_request_failed', 'timed out' );
			},
			20
		);
		wp_mail( 'admin@example.org', 'alert', 'Body' );
		$results = Plugin::collector()->flush();

		$this->assertCount( 1, $results );
		$this->assertSame( 'hook', $results[0]['notifier'] );
		$this->assertSame( 'alert', $results[0]['rule'] );
		$this->assertFalse( $results[0]['result']->ok );
		$this->assertSame( 'request failed: timed out', $results[0]['result']->error );
	}
}
