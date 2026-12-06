<?php
/**
 * The arguments of wp_mail(): recipients and headers.
 *
 * @package Noroshi
 */

namespace Noroshi\Tests;

use Noroshi\WpMail;
use PHPUnit\Framework\TestCase;

final class WpMailTest extends TestCase {

	public function test_to_as_a_string_with_cc_headers(): void {
		$mail = WpMail::parse(
			array(
				'to'      => 'a@example.com, Bob <b@example.com>',
				'subject' => 'Hi',
				'message' => 'Body',
				'headers' => "From: Site <site@example.com>\r\nCc: c@example.com, d@example.com\r\nContent-Type: text/html; charset=UTF-8",
			)
		);
		$this->assertSame( array( 'a@example.com', 'b@example.com', 'c@example.com', 'd@example.com' ), $mail->to );
		$this->assertSame( 'site@example.com', $mail->from );
		$this->assertSame( 'text/html', $mail->content_type );
		$this->assertSame( 'Hi', $mail->subject );
		$this->assertSame( 'Body', $mail->message );
	}

	public function test_to_and_headers_as_arrays(): void {
		$mail = WpMail::parse(
			array(
				'to'      => array( 'a@example.com', 'B <b@example.com>' ),
				'subject' => 'Hi',
				'message' => 'Body',
				'headers' => array( 'cc: c@example.com', 'CC: d@example.com', 'X-Other: x' ),
			)
		);
		$this->assertSame( array( 'a@example.com', 'b@example.com', 'c@example.com', 'd@example.com' ), $mail->to );
		$this->assertNull( $mail->from );
		$this->assertNull( $mail->content_type );
	}

	public function test_missing_or_odd_arguments(): void {
		$mail = WpMail::parse( array( 'to' => '' ) );
		$this->assertSame( array(), $mail->to );
		$this->assertSame( '', $mail->subject );
		$this->assertSame( '', $mail->message );
	}

	public function test_address(): void {
		$this->assertSame( 'a@example.com', WpMail::address( '"A, Inc." <a@example.com>' ) );
		$this->assertSame( 'a@example.com', WpMail::address( '  a@example.com ' ) );
	}
}
