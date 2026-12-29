<?php
/**
 * The Japanese translations in translations/ cover the code and readme.txt as they are now.
 *
 * They are imported by hand on translate.wordpress.org after a release (docs/development.md), so
 * a text changed without its translation would otherwise show in English, or with the old
 * translation, once the release is out.
 *
 * @package Noroshi
 */

namespace Noroshi\Tests;

use Gettext\Loader\PoLoader;
use Gettext\Translation;
use PHPUnit\Framework\TestCase;

final class TranslationsTest extends TestCase {

	private const ROOT = __DIR__ . '/..';

	public function test_the_code_is_translated(): void {
		$pot = (string) tempnam( sys_get_temp_dir(), 'noroshi' );
		// phpcs:ignore WordPress.PHP.DiscouragedPHPFunctions -- WordPress's own extractor is a command.
		exec( implode( ' ', array_map( 'escapeshellarg', array( PHP_BINARY, self::ROOT . '/vendor/wp-cli/wp-cli/php/boot-fs.php', 'i18n', 'make-pot', self::ROOT, $pot, '--include=noroshi.php,src', '--domain=noroshi' ) ) ) . ' 2>&1', $output, $status );
		$this->assertSame( 0, $status, implode( "\n", $output ) );
		$originals = array();
		foreach ( self::entries( $pot ) as $entry ) {
			$originals[] = $entry->getOriginal();
		}
		unlink( $pot );
		$this->assertNotEmpty( $originals );
		self::assert_covers( $originals, 'noroshi-ja.po' );
	}

	public function test_the_readme_is_translated(): void {
		self::assert_covers( self::readme_texts( (string) file_get_contents( self::ROOT . '/readme.txt' ) ), 'noroshi-readme-ja.po' );
	}

	/**
	 * Fails unless the file translates exactly these texts.
	 *
	 * @param list<string> $originals The texts.
	 * @param string       $file      The file in translations/.
	 */
	private static function assert_covers( array $originals, string $file ): void {
		$translated = array();
		$gone       = array();
		foreach ( self::entries( self::ROOT . "/translations/$file" ) as $entry ) {
			$original = $entry->getOriginal();
			if ( ! in_array( $original, $originals, true ) ) {
				$gone[] = $original;
			}
			if ( ! $entry->isTranslated() || $entry->getFlags()->has( 'fuzzy' ) ) {
				continue;
			}
			$translated[] = $original;
			self::assertSame( self::fixed_parts( $original ), self::fixed_parts( (string) $entry->getTranslation() ), "$file: placeholders and link targets of: $original" );
		}
		$missing = array_values( array_diff( array_unique( $originals ), $translated ) );
		self::assertSame( array(), $missing, "$file: translate these" );
		self::assertSame( array(), $gone, "$file: remove these, which are not used any more" );
	}

	/**
	 * The entries of a .po or .pot file.
	 *
	 * @param string $file The file.
	 * @return list<Translation>
	 */
	private static function entries( string $file ): array {
		$out = array();
		foreach ( ( new PoLoader() )->loadFile( $file ) as $entry ) {
			if ( $entry instanceof Translation ) {
				$out[] = $entry;
			}
		}
		return $out;
	}

	/**
	 * What a translation has to keep: placeholders and link targets.
	 *
	 * @param string $text The text.
	 * @return list<string>
	 */
	private static function fixed_parts( string $text ): array {
		preg_match_all( '/%(?:\d+\$)?[sd]|href="[^"]*"/', $text, $found );
		sort( $found[0] );
		return $found[0];
	}

	/**
	 * The texts translate.wordpress.org makes of readme.txt: the name, the short description, and
	 * each heading, paragraph and list item. Section titles it knows and version numbers are not
	 * among them. Of the markup, only links are converted, as readme.txt uses no other.
	 *
	 * @param string $readme The file.
	 * @return list<string>
	 */
	private static function readme_texts( string $readme ): array {
		list( $header, $body ) = explode( "\n== ", $readme, 2 );

		preg_match( '/^=== (.+) ===$/m', $header, $name );
		$blocks  = explode( "\n\n", trim( $header ) );
		$texts   = array( $name[1] ?? '', trim( (string) end( $blocks ) ) );
		$section = '';
		foreach ( explode( "\n", "== $body" ) as $line ) {
			$line = trim( $line );
			if ( 1 === preg_match( '/^== (.+) ==$/', $line, $m ) ) {
				$section = $m[1];
				if ( ! in_array( $section, array( 'Description', 'Installation', 'Frequently Asked Questions', 'Screenshots', 'Changelog' ), true ) ) {
					$texts[] = $section;
				}
			} elseif ( 1 === preg_match( '/^= (.+) =$/', $line, $m ) ) {
				if ( 'Changelog' !== $section ) {
					$texts[] = $m[1];
				}
			} elseif ( '' !== $line ) {
				$text    = (string) preg_replace( '/^(?:\*|\d+\.) /', '', $line );
				$texts[] = (string) preg_replace( '/\[([^\]]+)\]\(([^)]+)\)/', '<a href="$2">$1</a>', $text );
			}
		}
		return $texts;
	}
}
