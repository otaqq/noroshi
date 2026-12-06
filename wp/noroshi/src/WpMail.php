<?php
/**
 * The arguments of wp_mail().
 *
 * @package Noroshi
 */

namespace Noroshi;

/**
 * What noroshi reads from the arguments of wp_mail(): recipients (To and Cc),
 * the From and Content-Type headers, the subject and the message.
 */
final class WpMail {

	/**
	 * To and Cc addresses.
	 *
	 * @var list<string>
	 */
	public $to = array();

	/**
	 * The address of the From header, if any.
	 *
	 * @var string|null
	 */
	public $from;

	/**
	 * The media type of the Content-Type header (lower case, no parameters), if any.
	 *
	 * @var string|null
	 */
	public $content_type;

	/**
	 * The subject.
	 *
	 * @var string
	 */
	public $subject = '';

	/**
	 * The message as given.
	 *
	 * @var string
	 */
	public $message = '';

	/**
	 * Reads the `wp_mail` filter's array.
	 *
	 * @param array<mixed> $atts `to`, `subject`, `message`, `headers`, `attachments`.
	 * @return self
	 */
	public static function parse( array $atts ): self {
		$mail          = new self();
		$mail->to      = self::addresses( $atts['to'] ?? array() );
		$mail->subject = is_string( $atts['subject'] ?? null ) ? $atts['subject'] : '';
		$mail->message = is_string( $atts['message'] ?? null ) ? $atts['message'] : '';

		$headers = $atts['headers'] ?? array();
		if ( is_string( $headers ) ) {
			$headers = explode( "\n", str_replace( "\r\n", "\n", $headers ) );
		}
		foreach ( is_array( $headers ) ? $headers : array() as $line ) {
			if ( ! is_string( $line ) || false === strpos( $line, ':' ) ) {
				continue;
			}
			list( $name, $value ) = explode( ':', $line, 2 );
			switch ( strtolower( trim( $name ) ) ) {
				case 'from':
					$mail->from = self::address( $value );
					break;
				case 'cc':
					$mail->to = array_merge( $mail->to, self::addresses( $value ) );
					break;
				case 'content-type':
					$mail->content_type = strtolower( trim( explode( ';', $value, 2 )[0] ) );
					break;
			}
		}
		return $mail;
	}

	/**
	 * The address of `Name <address>` or of a bare address.
	 *
	 * @param string $mailbox The mailbox.
	 * @return string
	 */
	public static function address( string $mailbox ): string {
		if ( 1 === preg_match( '/<([^>]*)>\s*$/', $mailbox, $m ) ) {
			return trim( $m[1] );
		}
		return trim( $mailbox );
	}

	/**
	 * Addresses of a comma-separated string or a list, as wp_mail() splits them.
	 *
	 * @param mixed $addresses The addresses.
	 * @return list<string>
	 */
	private static function addresses( $addresses ): array {
		if ( is_string( $addresses ) ) {
			$addresses = explode( ',', $addresses );
		}
		$out = array();
		foreach ( is_array( $addresses ) ? $addresses : array() as $mailbox ) {
			if ( is_string( $mailbox ) && '' !== trim( $mailbox ) ) {
				$out[] = self::address( $mailbox );
			}
		}
		return $out;
	}
}
