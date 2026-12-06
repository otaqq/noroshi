<?php
/**
 * Starts WordPress with the plugin loaded, through the wp-phpunit test library.
 *
 * @package Noroshi
 */

require dirname( __DIR__, 2 ) . '/vendor/autoload.php';

putenv( 'WP_PHPUNIT__TESTS_CONFIG=' . __DIR__ . '/wp-tests-config.php' );

$noroshi_tests_dir = (string) getenv( 'WP_PHPUNIT__DIR' );
require $noroshi_tests_dir . '/includes/functions.php';

tests_add_filter(
	'muplugins_loaded',
	static function () {
		require dirname( __DIR__, 2 ) . '/noroshi.php';
	}
);

require $noroshi_tests_dir . '/includes/bootstrap.php';
