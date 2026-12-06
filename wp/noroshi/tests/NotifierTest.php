<?php
/**
 * Notifier configuration.
 *
 * @package Noroshi
 */

namespace Noroshi\Tests;

use Noroshi\Issues;
use Noroshi\Notifier;
use PHPUnit\Framework\TestCase;

final class NotifierTest extends TestCase {

	public function test_a_webhook_with_headers(): void {
		$issues = new Issues();
		$n      = Notifier::from_array(
			array(
				'name'    => 'hook',
				'type'    => 'webhook',
				'url'     => 'http://127.0.0.1:8080/hook',
				'headers' => array( 'Authorization' => 'Bearer t' ),
			),
			$issues
		);
		$this->assertSame( array(), $issues->all() );
		$this->assertNotNull( $n );
		$this->assertSame( 'webhook', $n->type );
		$this->assertSame( array( 'Authorization' => 'Bearer t' ), $n->headers );
	}

	/**
	 * @return array<string, array{array<string, mixed>, string}>
	 */
	public static function invalid_notifiers(): array {
		return array(
			'no name'            => array( array( 'type' => 'slack' ), 'notifier: `name` is required' ),
			'type not supported' => array(
				array(
					'name' => 'n',
					'type' => 'teams',
					'url'  => 'https://example.com/x',
				),
				'notifier "n": type "teams" is not available in the plugin yet (slack, discord, webhook)',
			),
			'unknown type'       => array(
				array(
					'name' => 'n',
					'type' => 'fax',
					'url'  => 'https://example.com/x',
				),
				'notifier "n": unknown type "fax"',
			),
			'no url'             => array(
				array(
					'name' => 'n',
					'type' => 'slack',
				),
				'notifier "n": `url` must be an http or https URL',
			),
			'not http'           => array(
				array(
					'name' => 'n',
					'type' => 'slack',
					'url'  => 'ftp://example.com/x',
				),
				'notifier "n": `url` must be an http or https URL',
			),
			'headers on slack'   => array(
				array(
					'name'    => 'n',
					'type'    => 'slack',
					'url'     => 'https://example.com/x',
					'headers' => array( 'A' => 'b' ),
				),
				'notifier "n": `headers` is for webhook only',
			),
			'bad header'         => array(
				array(
					'name'    => 'n',
					'type'    => 'webhook',
					'url'     => 'https://example.com/x',
					'headers' => array( 'A' => 1 ),
				),
				'notifier "n": `headers` must map header names to strings',
			),
		);
	}

	/**
	 * @dataProvider invalid_notifiers
	 *
	 * @param array<string, mixed> $config  A notifier as configured.
	 * @param string               $message The expected problem.
	 */
	public function test_invalid_notifiers_are_rejected( array $config, string $message ): void {
		$issues = new Issues();
		$this->assertNull( Notifier::from_array( $config, $issues ) );
		$this->assertSame( array( $message ), $issues->all() );
	}
}
