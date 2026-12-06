<?php
/**
 * The plugin's identity.
 *
 * @package Noroshi
 */

namespace Noroshi;

/**
 * The plugin's version and its start.
 */
final class Plugin {

	/**
	 * The plugin version, as in the plugin header of noroshi.php.
	 */
	public const VERSION = '0.1.0';

	/**
	 * The collector, once booted.
	 *
	 * @var Collector|null
	 */
	private static $collector;

	/**
	 * Starts the plugin: hooks into wp_mail(), WP-Cron and the admin screens, and loads the translations.
	 *
	 * @return void
	 */
	public static function boot(): void {
		self::collector();
		RetryQueue::register();
		add_action( 'init', array( self::class, 'load_translations' ) );
		if ( is_admin() ) {
			AdminPage::register();
		}
	}

	/**
	 * The collector, created and hooked on first use.
	 *
	 * @return Collector
	 */
	public static function collector(): Collector {
		if ( null === self::$collector ) {
			self::$collector = new Collector( Sender::wordpress() );
			self::$collector->register();
		}
		return self::$collector;
	}

	/**
	 * Loads the translations bundled in languages/.
	 *
	 * @return void
	 */
	public static function load_translations(): void {
		load_plugin_textdomain( 'noroshi', false, plugin_basename( dirname( __DIR__ ) ) . '/languages' );
	}
}
