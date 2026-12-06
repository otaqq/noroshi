<?php
/**
 * Settings → noroshi: webhook URLs and subject words.
 *
 * @package Noroshi
 */

namespace Noroshi\Tests\WordPress;

use Noroshi\AdminPage;
use Noroshi\Settings;
use WP_UnitTestCase;

final class AdminPageTest extends WP_UnitTestCase {

	public function set_up(): void {
		parent::set_up();
		delete_option( Settings::OPTION );
	}

	public function test_the_type_comes_from_the_url(): void {
		$this->assertSame( 'slack', AdminPage::type_of( 'https://hooks.slack.com/services/T/B/x' ) );
		$this->assertSame( 'discord', AdminPage::type_of( 'https://discord.com/api/webhooks/1/x' ) );
		$this->assertSame( 'discord', AdminPage::type_of( 'https://discordapp.com/api/webhooks/1/x' ) );
		$this->assertSame( 'webhook', AdminPage::type_of( 'https://example.com/hook' ) );
	}

	public function test_saving_stores_notifiers_and_one_rule_per_word(): void {
		$errors = AdminPage::save( "https://hooks.slack.com/services/T/B/x\r\n\r\nhttps://discord.com/api/webhooks/1/x\n", "Wordfence\n  UpdraftPlus \n" );

		$this->assertSame( array(), $errors );
		$this->assertSame(
			array(
				'notifier' => array(
					array(
						'name' => 'slack-1',
						'type' => 'slack',
						'url'  => 'https://hooks.slack.com/services/T/B/x',
					),
					array(
						'name' => 'discord-2',
						'type' => 'discord',
						'url'  => 'https://discord.com/api/webhooks/1/x',
					),
				),
				'rule'     => array(
					array(
						'name'    => 'Wordfence',
						'subject' => 'Wordfence',
						'notify'  => array( 'slack-1', 'discord-2' ),
					),
					array(
						'name'    => 'UpdraftPlus',
						'subject' => 'UpdraftPlus',
						'notify'  => array( 'slack-1', 'discord-2' ),
					),
				),
				'words'    => array( 'Wordfence', 'UpdraftPlus' ),
			),
			get_option( Settings::OPTION )
		);
		$this->assertSame( array( 'https://hooks.slack.com/services/T/B/x', 'https://discord.com/api/webhooks/1/x' ), AdminPage::urls() );
		$this->assertSame( array( 'Wordfence', 'UpdraftPlus' ), AdminPage::words() );
	}

	public function test_no_words_forwards_all_mail(): void {
		AdminPage::save( 'https://example.com/hook', '' );
		$settings = Settings::load();
		$this->assertCount( 1, $settings->rules );
		$this->assertNull( $settings->rules[0]->subject );
		$this->assertSame( array(), AdminPage::words() );
	}

	public function test_invalid_urls_are_reported_and_left_out(): void {
		$errors = AdminPage::save( "not a url\nhttps://example.com/hook", '' );
		$this->assertCount( 1, $errors );
		$this->assertStringContainsString( 'not a url', $errors[0] );
		$this->assertSame( array( 'https://example.com/hook' ), AdminPage::urls() );
	}

	public function test_no_urls_means_nothing_is_forwarded(): void {
		AdminPage::save( '', 'Wordfence' );
		$this->assertSame( array(), Settings::load()->rules );
		$this->assertSame( array( 'Wordfence' ), AdminPage::words(), 'the words are kept for when a URL is added' );
	}

	public function test_send_test_reports_each_url(): void {
		AdminPage::save( "https://hooks.slack.com/services/T/B/x\nhttps://example.com/hook", '' );
		add_filter(
			'pre_http_request',
			static function ( $pre, array $args, string $url ) {
				return array(
					'headers'  => array(),
					'body'     => '',
					'response' => array(
						'code'    => false === strpos( $url, 'slack' ) ? 404 : 200,
						'message' => '',
					),
					'cookies'  => array(),
				);
			},
			10,
			3
		);
		$lines = AdminPage::send_test();
		$this->assertCount( 2, $lines );
		$this->assertTrue( $lines[0]['ok'] );
		$this->assertStringContainsString( 'hooks.slack.com', $lines[0]['message'] );
		$this->assertFalse( $lines[1]['ok'] );
		$this->assertStringContainsString( 'HTTP 404', $lines[1]['message'] );
	}

	public function test_the_page_shows_the_saved_values(): void {
		$admin = self::factory()->user->create( array( 'role' => 'administrator' ) );
		$this->assertIsInt( $admin );
		wp_set_current_user( $admin );
		AdminPage::save( 'https://example.com/hook', 'Wordfence' );
		ob_start();
		AdminPage::render();
		$html = (string) ob_get_clean();
		$this->assertStringContainsString( 'https://example.com/hook', $html );
		$this->assertStringContainsString( 'Wordfence', $html );
		$this->assertStringContainsString( 'name="_wpnonce"', $html );
	}
}
