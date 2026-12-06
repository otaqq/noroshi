<?php
/**
 * One delivery attempt and how its failure is reported.
 *
 * @package Noroshi
 */

namespace Noroshi\Tests;

use Noroshi\Issues;
use Noroshi\Notification;
use Noroshi\Notifier;
use Noroshi\Sender;
use PHPUnit\Framework\TestCase;

final class SenderTest extends TestCase {

	private const URL = 'https://hooks.example.com/services/T000/B000/secret-token';

	/**
	 * The requests the fake transport received.
	 *
	 * @var list<array{string, array<string, string>, array<mixed>}>
	 */
	private $requests = array();

	/**
	 * A sender whose transport records the request and answers `$answer`.
	 *
	 * @param array{status: int, body: string, retry_after: int|null}|string $answer A response, or a transport error.
	 */
	private function sender( $answer ): Sender {
		return new Sender(
			function ( string $url, array $headers, array $body ) use ( $answer ) {
				$this->requests[] = array( $url, $headers, $body );
				return $answer;
			}
		);
	}

	/**
	 * A valid notifier.
	 *
	 * @param array<string, mixed> $config Fields over a Slack notifier.
	 */
	private static function notifier( array $config = array() ): Notifier {
		$issues = new Issues();
		$n      = Notifier::from_array(
			$config + array(
				'name' => 'ops',
				'type' => 'slack',
				'url'  => self::URL,
			),
			$issues
		);
		self::assertNotNull( $n );
		return $n;
	}

	private static function notification(): Notification {
		return new Notification( 'Alert', 'body', 'wp@example.com', array( 'admin@example.com' ), null, 'r', null );
	}

	public function test_a_2xx_answer_is_success(): void {
		$result = $this->sender(
			array(
				'status'      => 204,
				'body'        => '',
				'retry_after' => null,
			)
		)->send( self::notifier(), self::notification() );

		$this->assertTrue( $result->ok );
		$this->assertNull( $result->error );
		$this->assertCount( 1, $this->requests );
		[ $url, $headers, $body ] = $this->requests[0];
		$this->assertSame( self::URL, $url );
		$this->assertSame( array( 'Content-Type' => 'application/json' ), $headers );
		$this->assertSame( 'Alert', $body['text'] );
	}

	public function test_webhook_headers_are_sent(): void {
		$this->sender(
			array(
				'status'      => 200,
				'body'        => 'ok',
				'retry_after' => null,
			)
		)->send(
			self::notifier(
				array(
					'type'    => 'webhook',
					'headers' => array( 'Authorization' => 'Bearer t' ),
				)
			),
			self::notification()
		);
		$this->assertSame(
			array(
				'Content-Type'  => 'application/json',
				'Authorization' => 'Bearer t',
			),
			$this->requests[0][1]
		);
	}

	/**
	 * @return array<string, array{int, bool}>
	 */
	public static function statuses(): array {
		return array(
			'HTTP 400' => array( 400, false ),
			'HTTP 404' => array( 404, false ),
			'HTTP 408' => array( 408, true ),
			'HTTP 429' => array( 429, true ),
			'HTTP 500' => array( 500, true ),
			'HTTP 503' => array( 503, true ),
		);
	}

	/**
	 * @dataProvider statuses
	 *
	 * @param int  $status    The answer's status.
	 * @param bool $retryable Whether trying again may help.
	 */
	public function test_failed_statuses_and_whether_to_retry( int $status, bool $retryable ): void {
		$result = $this->sender(
			array(
				'status'      => $status,
				'body'        => ' no_service ',
				'retry_after' => 30,
			)
		)->send( self::notifier(), self::notification() );

		$this->assertFalse( $result->ok );
		$this->assertSame( "HTTP $status: no_service", $result->error );
		$this->assertSame( $retryable, $result->retryable );
		$this->assertSame( 30, $result->retry_after );
	}

	public function test_a_long_error_body_is_cut_and_an_empty_one_left_out(): void {
		$long = $this->sender(
			array(
				'status'      => 500,
				'body'        => str_repeat( 'e', 1000 ),
				'retry_after' => null,
			)
		)->send( self::notifier(), self::notification() );
		$this->assertSame( 'HTTP 500: ' . str_repeat( 'e', 299 ) . '…', $long->error );

		$empty = $this->sender(
			array(
				'status'      => 500,
				'body'        => '',
				'retry_after' => null,
			)
		)->send( self::notifier(), self::notification() );
		$this->assertSame( 'HTTP 500', $empty->error );
	}

	public function test_a_transport_error_is_retryable_and_never_shows_the_url(): void {
		$result = $this->sender( 'cURL error 28: timed out reaching ' . self::URL )->send( self::notifier(), self::notification() );

		$this->assertFalse( $result->ok );
		$this->assertTrue( $result->retryable );
		$this->assertSame( 'request failed: cURL error 28: timed out reaching [url]', $result->error );
	}

	public function test_an_error_body_that_echoes_the_url_does_not_show_it(): void {
		$result = $this->sender(
			array(
				'status'      => 404,
				'body'        => 'no webhook at ' . self::URL,
				'retry_after' => null,
			)
		)->send( self::notifier(), self::notification() );
		$this->assertSame( 'HTTP 404: no webhook at [url]', $result->error );
	}
}
