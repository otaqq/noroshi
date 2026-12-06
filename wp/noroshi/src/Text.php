<?php
/**
 * Text helpers shared by the payloads: lengths in UTF-16 code units, cuts and
 * Unicode-aware trimming, as in the watcher.
 *
 * @package Noroshi
 */

namespace Noroshi;

/**
 * Vendors count message lengths in characters or UTF-16 code units; counting
 * UTF-16 units is never less than either, so a cut to that count is safe.
 */
final class Text {

	/**
	 * Valid UTF-8: invalid bytes become U+FFFD.
	 *
	 * @param string $text Any bytes.
	 * @return string
	 */
	public static function clean( string $text ): string {
		if ( 1 === preg_match( '//u', $text ) ) {
			return $text;
		}
		return htmlspecialchars_decode( htmlspecialchars( $text, ENT_NOQUOTES | ENT_SUBSTITUTE, 'UTF-8' ), ENT_NOQUOTES );
	}

	/**
	 * Length in UTF-16 code units: one per character, two above U+FFFF.
	 *
	 * @param string $text Valid UTF-8.
	 * @return int
	 */
	public static function utf16_len( string $text ): int {
		return (int) preg_match_all( '/./su', $text ) + (int) preg_match_all( '/[\x{10000}-\x{10FFFF}]/u', $text );
	}

	/**
	 * Cuts `$text` to at most `$max` UTF-16 code units, ending with "…" when cut.
	 *
	 * @param string $text Valid UTF-8.
	 * @param int    $max  The limit.
	 * @return string
	 */
	public static function truncate( string $text, int $max ): string {
		if ( self::utf16_len( $text ) <= $max ) {
			return $text;
		}
		if ( $max <= 0 ) {
			return '';
		}
		$out  = '';
		$used = 0;
		foreach ( (array) preg_split( '//u', $text, -1, PREG_SPLIT_NO_EMPTY ) as $char ) {
			$len = 4 === strlen( (string) $char ) ? 2 : 1;
			if ( $used + $len > $max - 1 ) {
				break;
			}
			$out  .= $char;
			$used += $len;
		}
		return $out . '…';
	}

	/**
	 * `$text` without trailing Unicode whitespace.
	 *
	 * @param string $text Valid UTF-8.
	 * @return string
	 */
	public static function trim_end( string $text ): string {
		return (string) preg_replace( '/(*UCP)[\s\x{85}]+\z/u', '', $text );
	}

	/**
	 * Whether `$text` is empty or only whitespace.
	 *
	 * @param string $text Valid UTF-8.
	 * @return bool
	 */
	public static function is_blank( string $text ): bool {
		return '' === self::trim_end( $text );
	}
}
