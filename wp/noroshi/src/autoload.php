<?php
/**
 * Loads the plugin's classes: `Noroshi\Foo` from `src/Foo.php`. The plugin
 * ships without Composer's autoloader, which is for development tools only.
 *
 * @package Noroshi
 */

defined( 'ABSPATH' ) || exit;

spl_autoload_register(
	static function ( $class_name ) {
		$prefix = 'Noroshi\\';
		if ( 0 !== strncmp( $class_name, $prefix, strlen( $prefix ) ) ) {
			return;
		}
		$file = __DIR__ . '/' . str_replace( '\\', '/', substr( $class_name, strlen( $prefix ) ) ) . '.php';
		if ( is_file( $file ) ) {
			require $file;
		}
	}
);
