<?php
/**
 * The plugin loads inside WordPress.
 *
 * @package Noroshi
 */

namespace Noroshi\Tests\WordPress;

use WP_UnitTestCase;

final class LoadTest extends WP_UnitTestCase {

	public function test_the_plugin_is_loaded(): void {
		$this->assertTrue( class_exists( \Noroshi\Plugin::class ) );
	}
}
