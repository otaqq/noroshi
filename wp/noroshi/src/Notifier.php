<?php
/**
 * One notifier of the configuration (docs/config.md, `notifier`).
 *
 * @package Noroshi
 */

namespace Noroshi;

/**
 * Where notifications go: a type the plugin has and its URL; a webhook may
 * add HTTP headers. The URL and the headers are secrets.
 */
final class Notifier {

	/**
	 * Every type in docs/config.md, including those only the watcher has.
	 */
	private const KNOWN_TYPES = array( 'slack', 'discord', 'teams', 'google-chat', 'telegram', 'webhook' );

	/**
	 * The notifier's name, referenced by rules.
	 *
	 * @var string
	 */
	public $name;

	/**
	 * One of Payload::TYPES.
	 *
	 * @var string
	 */
	public $type;

	/**
	 * The webhook URL.
	 *
	 * @var string
	 */
	public $url;

	/**
	 * Extra HTTP headers (webhook only).
	 *
	 * @var array<string, string>
	 */
	public $headers = array();

	/**
	 * Builds a notifier from its configured fields.
	 *
	 * @param array<mixed> $config The notifier's fields.
	 * @param Issues       $issues Where problems are recorded.
	 * @return self|null Null when a field is missing or invalid.
	 */
	public static function from_array( array $config, Issues $issues ): ?self {
		if ( ! isset( $config['name'] ) || ! is_string( $config['name'] ) || '' === $config['name'] ) {
			$issues->add( 'notifier: `name` is required' );
			return null;
		}
		$ctx  = sprintf( 'notifier "%s"', $config['name'] );
		$type = $config['type'] ?? null;
		if ( ! is_string( $type ) || ! in_array( $type, self::KNOWN_TYPES, true ) ) {
			$issues->add( sprintf( '%s: unknown type "%s"', $ctx, is_scalar( $type ) ? (string) $type : '' ) );
			return null;
		}
		if ( ! in_array( $type, Payload::TYPES, true ) ) {
			$issues->add( sprintf( '%s: type "%s" is not available in the plugin yet (%s)', $ctx, $type, implode( ', ', Payload::TYPES ) ) );
			return null;
		}

		$notifier       = new self();
		$notifier->name = $config['name'];
		$notifier->type = $type;
		$before         = count( $issues->all() );

		$url = $config['url'] ?? null;
		if ( is_string( $url ) && 1 === preg_match( '#^https?://#i', $url ) && false !== filter_var( $url, FILTER_VALIDATE_URL ) ) {
			$notifier->url = $url;
		} else {
			$issues->add( "$ctx: `url` must be an http or https URL" );
		}

		$headers = $config['headers'] ?? array();
		if ( array() !== $headers && 'webhook' !== $type ) {
			$issues->add( "$ctx: `headers` is for webhook only" );
		} elseif ( is_array( $headers ) ) {
			foreach ( $headers as $header => $value ) {
				if ( ! is_string( $header ) || ! is_string( $value ) ) {
					$issues->add( "$ctx: `headers` must map header names to strings" );
					break;
				}
				$notifier->headers[ $header ] = $value;
			}
		} else {
			$issues->add( "$ctx: `headers` must map header names to strings" );
		}

		return count( $issues->all() ) === $before ? $notifier : null;
	}
}
