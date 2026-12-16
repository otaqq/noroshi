<?php
/**
 * Delivering a notification: one HTTP POST per notifier.
 *
 * @package Noroshi
 */

namespace Noroshi;

/**
 * Posts the payload through a transport and turns the answer into a
 * SendResult. One attempt only: the plugin retries later, from WP-Cron.
 *
 * @phpstan-type Answer array{status: int, body: string, retry_after: int|null}
 * @phpstan-type Transport callable(string, array<string, string>, array<string, mixed>): (Answer|string)
 */
final class Sender {

	/**
	 * Per-request timeout in seconds; the visitor does not wait for it.
	 */
	public const TIMEOUT = 5;

	/**
	 * How much of an error response body is kept in the error message.
	 */
	private const ERROR_BODY_LIMIT = 300;

	/**
	 * Posts JSON and returns the answer, or an error message.
	 *
	 * @var callable
	 * @phpstan-var Transport
	 */
	private $transport;

	/**
	 * Constructor.
	 *
	 * @param callable $transport `fn( $url, $headers, $body )` returning
	 *                            `{status, body, retry_after}` or an error message.
	 * @phpstan-param Transport $transport
	 */
	public function __construct( callable $transport ) {
		$this->transport = $transport;
	}

	/**
	 * A sender that posts with the WordPress HTTP API, to safe URLs only
	 * (wp_safe_remote_post(): no private or loopback addresses, other than
	 * the site's own host).
	 *
	 * @return self
	 */
	public static function wordpress(): self {
		return new self(
			static function ( string $url, array $headers, array $body ) {
				$json = wp_json_encode( $body );
				if ( false === $json ) {
					return 'cannot encode the notification as JSON';
				}
				$response = wp_safe_remote_post(
					$url,
					array(
						'headers'    => $headers,
						'body'       => $json,
						'timeout'    => self::TIMEOUT,
						'user-agent' => 'noroshi-wp/' . Plugin::VERSION,
					)
				);
				if ( is_wp_error( $response ) ) {
					return $response->get_error_message();
				}
				$retry_after = wp_remote_retrieve_header( $response, 'retry-after' );
				return array(
					'status'      => (int) wp_remote_retrieve_response_code( $response ),
					'body'        => wp_remote_retrieve_body( $response ),
					'retry_after' => is_string( $retry_after ) && ctype_digit( trim( $retry_after ) ) ? (int) trim( $retry_after ) : null,
				);
			}
		);
	}

	/**
	 * Delivers `$n` through `$notifier`, once.
	 *
	 * @param Notifier     $notifier Where to.
	 * @param Notification $n        What.
	 * @return SendResult
	 */
	public function send( Notifier $notifier, Notification $n ): SendResult {
		$headers = array_merge( array( 'Content-Type' => 'application/json' ), $notifier->headers );
		$answer  = ( $this->transport )( $notifier->url, $headers, Payload::body( $notifier->type, $n ) );
		$hide    = static function ( string $text ) use ( $notifier ): string {
			return str_replace( $notifier->url, '[url]', $text );
		};

		if ( is_string( $answer ) ) {
			return new SendResult( false, 'request failed: ' . $hide( $answer ), true );
		}
		$status = $answer['status'];
		if ( $status >= 200 && $status < 300 ) {
			return new SendResult( true );
		}
		$body  = Text::truncate( trim( Text::clean( $answer['body'] ) ), self::ERROR_BODY_LIMIT );
		$error = "HTTP $status" . ( '' === $body ? '' : ': ' . $body );
		return new SendResult( false, $hide( $error ), 408 === $status || 429 === $status || $status >= 500, $answer['retry_after'] );
	}
}
