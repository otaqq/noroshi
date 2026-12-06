<?php
/**
 * HTML mail converted to text.
 *
 * @package Noroshi
 */

namespace Noroshi\Tests;

use Noroshi\Html;
use PHPUnit\Framework\TestCase;

final class HtmlTest extends TestCase {

	public function test_the_shared_html_only_mail(): void {
		$html = '<html><body><h1>Contact</h1><p>Name: <b>Taro</b></p><p>Message: hello &amp; thanks</p></body></html>';
		$this->assertSame( "Contact\n\nName: Taro\n\nMessage: hello & thanks", Html::to_text( $html ) );
	}

	public function test_head_style_and_script_are_dropped(): void {
		$html = '<html><head><title>T</title><style>p{color:red}</style></head><body><script>x()</script><p>Body</p></body></html>';
		$this->assertSame( 'Body', Html::to_text( $html ) );
	}

	public function test_line_breaks_and_spaces(): void {
		$html = "<div>a<br>b<br/>c</div>\r\n<p>  d&nbsp;&nbsp; e  </p><ul><li>one</li><li>two</li></ul>";
		$this->assertSame( "a\nb\nc\n\nd e\n\none\ntwo", Html::to_text( $html ) );
	}

	public function test_plain_text_is_normalised(): void {
		$this->assertSame( "line 1\nline 2", Html::normalize( "line 1  \r\nline 2\r\n\r\n" ) );
	}
}
