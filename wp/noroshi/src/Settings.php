<?php
/**
 * The stored settings.
 *
 * @package Noroshi
 */

namespace Noroshi;

/**
 * Notifiers and rules, stored in the option `noroshi_settings` with the keys
 * of config.md (`notifier`, `rule`). Invalid entries are skipped and reported.
 */
final class Settings {

	/**
	 * The option name.
	 */
	public const OPTION = 'noroshi_settings';

	/**
	 * Notifiers by name.
	 *
	 * @var array<string, Notifier>
	 */
	public $notifiers = array();

	/**
	 * Rules in order.
	 *
	 * @var list<Rule>
	 */
	public $rules = array();

	/**
	 * What was wrong with the stored settings.
	 *
	 * @var Issues
	 */
	public $issues;

	/**
	 * Reads the option.
	 *
	 * @return self
	 */
	public static function load(): self {
		return self::from_array( get_option( self::OPTION, array() ) );
	}

	/**
	 * Reads stored settings.
	 *
	 * @param mixed $config The option's value.
	 * @return self
	 */
	public static function from_array( $config ): self {
		$settings         = new self();
		$settings->issues = new Issues();
		if ( ! is_array( $config ) ) {
			return $settings;
		}
		foreach ( self::entries( $config, 'notifier', $settings->issues ) as $entry ) {
			$notifier = Notifier::from_array( $entry, $settings->issues );
			if ( null !== $notifier ) {
				$settings->notifiers[ $notifier->name ] = $notifier;
			}
		}
		foreach ( self::entries( $config, 'rule', $settings->issues ) as $entry ) {
			$rule = Rule::from_array( $entry, $settings->issues );
			if ( null !== $rule ) {
				$settings->rules[] = $rule;
			}
		}
		return $settings;
	}

	/**
	 * The tables in `$config[ $key ]`.
	 *
	 * @param array<mixed> $config The settings.
	 * @param string       $key    `notifier` or `rule`.
	 * @param Issues       $issues Where to report.
	 * @return list<array<mixed>>
	 */
	private static function entries( array $config, string $key, Issues $issues ): array {
		$out = array();
		foreach ( is_array( $config[ $key ] ?? null ) ? $config[ $key ] : array() as $entry ) {
			if ( is_array( $entry ) ) {
				$out[] = $entry;
			} else {
				$issues->add( "$key: each entry must be a table" );
			}
		}
		return $out;
	}
}
