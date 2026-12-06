<?php
/**
 * Request bodies, against the shared fixtures.
 *
 * @package Noroshi
 */

namespace Noroshi\Tests;

use Noroshi\Notification;
use Noroshi\Payload;
use PHPUnit\Framework\TestCase;

/**
 * @phpstan-type FixtureText string|array{repeat: string, times: int}
 * @phpstan-type FixtureNotification array{title: FixtureText, body: FixtureText, from: FixtureText, to: list<FixtureText>, date: string|null, rule: string, mailbox: string|null}
 */
final class PayloadTest extends TestCase {

	/**
	 * Every case of `fixtures/payloads/*.json`, for each type the plugin has.
	 *
	 * @return array<string, array{string, FixtureNotification, array<mixed>}>
	 */
	public static function shared_fixtures(): array {
		$files = glob( dirname( __DIR__, 3 ) . '/fixtures/payloads/*.json' );
		self::assertNotEmpty( $files, 'no payload fixtures found' );
		$cases = array();
		foreach ( (array) $files as $file ) {
			/**
			 * The fixture file.
			 *
			 * @var array{cases: list<array{name: string, notification: FixtureNotification, expect: array<string, array<mixed>>}>} $fixture
			 */
			$fixture = json_decode( (string) file_get_contents( $file ), true );
			foreach ( $fixture['cases'] as $case ) {
				foreach ( Payload::TYPES as $type ) {
					$cases[ basename( $file ) . ': ' . $case['name'] . " ($type)" ] = array( $type, $case['notification'], $case['expect'][ $type ] );
				}
			}
		}
		return $cases;
	}

	/**
	 * @dataProvider shared_fixtures
	 *
	 * @param string              $type   The notifier type.
	 * @param FixtureNotification $n      The notification.
	 * @param array<mixed>        $expect The body the Rust implementation sends.
	 */
	public function test_shared_fixture( string $type, array $n, array $expect ): void {
		$notification = new Notification(
			self::text( $n['title'] ),
			self::text( $n['body'] ),
			self::text( $n['from'] ),
			array_map( array( self::class, 'text' ), $n['to'] ),
			$n['date'],
			$n['rule'],
			$n['mailbox']
		);
		$this->assertSame( self::sorted( $expect ), self::sorted( Payload::body( $type, $notification ) ) );
	}

	/**
	 * A fixture string: as written, or `{"repeat": s, "times": n}`.
	 *
	 * @param FixtureText $v The fixture value.
	 */
	private static function text( $v ): string {
		return is_string( $v ) ? $v : str_repeat( $v['repeat'], $v['times'] );
	}

	/**
	 * Sorts the keys of every JSON object, so that key order does not count.
	 *
	 * @param array<mixed> $value A decoded JSON value.
	 * @return array<mixed>
	 */
	private static function sorted( array $value ): array {
		foreach ( $value as $k => $v ) {
			if ( is_array( $v ) ) {
				$value[ $k ] = self::sorted( $v );
			}
		}
		if ( array_values( $value ) !== $value ) {
			ksort( $value );
		}
		return $value;
	}
}
