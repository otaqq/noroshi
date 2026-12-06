<?php
/**
 * The version and requirements in the plugin header and in readme.txt.
 *
 * @package Noroshi
 */

namespace Noroshi\Tests;

use PHPUnit\Framework\TestCase;

/**
 * WordPress reads the plugin header, the plugin directory reads readme.txt;
 * they must say the same.
 */
final class PluginHeaderTest extends TestCase {

	/**
	 * `Name: value` lines of a header.
	 *
	 * @return array<string, string>
	 */
	private static function fields( string $file ): array {
		$text = (string) file_get_contents( dirname( __DIR__ ) . '/' . $file );
		preg_match_all( '/^[ \t\/*#@]*([A-Za-z][A-Za-z ]*?):[ \t]*(\S.*?)\s*$/m', $text, $m, PREG_SET_ORDER );
		$out = array();
		foreach ( $m as $line ) {
			$out[ $line[1] ] ??= $line[2];
		}
		return $out;
	}

	public function test_the_plugin_header_and_the_readme_agree(): void {
		$plugin = self::fields( 'noroshi.php' );
		$readme = self::fields( 'readme.txt' );

		$this->assertMatchesRegularExpression( '/^\d+\.\d+\.\d+$/', $plugin['Version'] );
		$this->assertSame( $plugin['Version'], \Noroshi\Plugin::VERSION );
		$this->assertSame( $plugin['Version'], $readme['Stable tag'] );
		$this->assertSame( $plugin['Requires PHP'], $readme['Requires PHP'] );
		$this->assertSame( $plugin['Requires at least'], $readme['Requires at least'] );
		$this->assertSame( $plugin['License'], $readme['License'] );
	}

	public function test_the_required_php_version_matches_composer(): void {
		$composer = json_decode( (string) file_get_contents( dirname( __DIR__ ) . '/composer.json' ), true );
		$this->assertIsArray( $composer );
		$this->assertIsArray( $composer['require'] );
		$this->assertSame( '>=' . self::fields( 'noroshi.php' )['Requires PHP'], $composer['require']['php'] );
	}
}
