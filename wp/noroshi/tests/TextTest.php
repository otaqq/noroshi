<?php
/**
 * Lengths and cuts in UTF-16 code units.
 *
 * @package Noroshi
 */

namespace Noroshi\Tests;

use Noroshi\Text;
use PHPUnit\Framework\TestCase;

final class TextTest extends TestCase {

	public function test_truncate_counts_utf16_and_marks_the_cut(): void {
		$this->assertSame( 'abc', Text::truncate( 'abc', 3 ) );
		$this->assertSame( 'ab…', Text::truncate( 'abcd', 3 ) );
		$this->assertSame( '不正ロ…', Text::truncate( '不正ログイン', 4 ) );
		// 😀 is two UTF-16 units: it does not fit in the 2 units left before "…".
		$this->assertSame( 'a…', Text::truncate( 'a😀b', 3 ) );
		$this->assertSame( '', Text::truncate( 'abc', 0 ) );
		$this->assertLessThanOrEqual( 3000, Text::utf16_len( Text::truncate( str_repeat( 'x', 10000 ), 3000 ) ) );
	}

	public function test_utf16_len(): void {
		$this->assertSame( 0, Text::utf16_len( '' ) );
		$this->assertSame( 3, Text::utf16_len( 'あいう' ) );
		$this->assertSame( 4, Text::utf16_len( 'a😀b' ) );
	}

	public function test_trailing_unicode_whitespace_is_trimmed(): void {
		$this->assertSame( "a\n b", Text::trim_end( "a\n b\u{3000}\n\t \u{00A0}" ) );
		$this->assertTrue( Text::is_blank( " \u{3000}\n" ) );
		$this->assertFalse( Text::is_blank( ' x ' ) );
	}

	public function test_invalid_utf8_is_replaced_not_dropped(): void {
		$this->assertSame( "a\u{FFFD}b", Text::clean( "a\xffb" ) );
		$this->assertSame( 'ok', Text::clean( 'ok' ) );
	}
}
