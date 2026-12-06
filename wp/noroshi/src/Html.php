<?php
/**
 * Mail bodies as plain text.
 *
 * @package Noroshi
 */

namespace Noroshi;

/**
 * Converts HTML mail to text, as the watcher does: the text only, block
 * elements on their own lines, entities decoded.
 */
final class Html {

	/**
	 * The text of an HTML body.
	 *
	 * @param string $html The HTML.
	 * @return string
	 */
	public static function to_text( string $html ): string {
		$text = self::replace( '#<(head|style|script)\b[^>]*>.*?</\1\s*>#is', '', $html );
		$text = self::replace( '#<br\s*/?>#i', "\n", $text );
		$text = self::replace( '#</?(p|div|h[1-6]|ul|ol|tr|table|blockquote|pre|hr|section|article|header|footer)\b[^>]*>#i', "\n", $text );
		$text = self::replace( array( '#<li\b[^>]*>#i', '#</li\s*>#i' ), array( "\n", '' ), $text );
		// phpcs:ignore WordPress.WP.AlternativeFunctions.strip_tags_strip_tags -- head, style and script are already gone, and this runs without WordPress in the unit tests
		$text = html_entity_decode( strip_tags( $text ), ENT_QUOTES | ENT_HTML5, 'UTF-8' );
		$text = self::replace( '/[ \t\x{00A0}]+/u', ' ', $text );
		$text = self::replace( '/ *\n */', "\n", $text );
		$text = self::replace( '/\n{3,}/', "\n\n", $text );
		return trim( $text );
	}

	/**
	 * A text body with LF line endings and no trailing whitespace.
	 *
	 * @param string $text The text.
	 * @return string
	 */
	public static function normalize( string $text ): string {
		$text = str_replace( array( "\r\n", "\r" ), "\n", $text );
		return rtrim( self::replace( '/[ \t]+\n/', "\n", $text ) );
	}

	/**
	 * `preg_replace` that leaves the text as it is on an error (invalid UTF-8).
	 *
	 * @param string|list<string> $pattern     The pattern.
	 * @param string|list<string> $replacement The replacement.
	 * @param string              $text        The text.
	 * @return string
	 */
	private static function replace( $pattern, $replacement, string $text ): string {
		$out = preg_replace( $pattern, $replacement, str_replace( array( "\r\n", "\r" ), "\n", $text ) );
		return null === $out ? $text : $out;
	}
}
