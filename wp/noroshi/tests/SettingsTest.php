<?php
/**
 * Notifiers and rules read from the stored settings.
 *
 * @package Noroshi
 */

namespace Noroshi\Tests;

use Noroshi\Settings;
use PHPUnit\Framework\TestCase;

final class SettingsTest extends TestCase {

	public function test_notifiers_by_name_and_rules_in_order(): void {
		$s = Settings::from_array(
			array(
				'notifier' => array(
					array(
						'name' => 'slack',
						'type' => 'slack',
						'url'  => 'https://hooks.example.com/a',
					),
				),
				'rule'     => array(
					array(
						'name'    => 'wordfence',
						'subject' => 'Wordfence',
						'notify'  => array( 'slack' ),
					),
				),
			)
		);
		$this->assertSame( array( 'slack' ), array_keys( $s->notifiers ) );
		$this->assertSame( 'wordfence', $s->rules[0]->name );
		$this->assertTrue( $s->issues->is_empty() );
	}

	public function test_invalid_entries_are_skipped_and_reported(): void {
		$s = Settings::from_array(
			array(
				'notifier' => array( array( 'name' => 'x' ), 'junk' ),
				'rule'     => array( array( 'name' => 'r' ) ),
			)
		);
		$this->assertSame( array(), $s->notifiers );
		$this->assertSame( array(), $s->rules );
		$this->assertFalse( $s->issues->is_empty() );
	}

	public function test_not_an_array(): void {
		$s = Settings::from_array( false );
		$this->assertSame( array(), $s->notifiers );
		$this->assertSame( array(), $s->rules );
	}
}
