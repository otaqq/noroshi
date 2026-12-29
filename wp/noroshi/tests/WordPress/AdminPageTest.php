<?php
/**
 * Settings → noroshi: webhooks, and rules that send to them.
 *
 * @package Noroshi
 */

namespace Noroshi\Tests\WordPress;

use Noroshi\AdminPage;
use Noroshi\MailMeta;
use Noroshi\Notification;
use Noroshi\RetryQueue;
use Noroshi\Rules;
use Noroshi\SendResult;
use Noroshi\Settings;
use WP_UnitTestCase;

final class AdminPageTest extends WP_UnitTestCase {

	public function set_up(): void {
		parent::set_up();
		delete_option( Settings::OPTION );
		delete_option( RetryQueue::OPTION );
	}

	public function test_the_type_comes_from_the_url(): void {
		$this->assertSame( 'slack', AdminPage::type_of( 'https://hooks.slack.com/services/T/B/x' ) );
		$this->assertSame( 'discord', AdminPage::type_of( 'https://discord.com/api/webhooks/1/x' ) );
		$this->assertSame( 'discord', AdminPage::type_of( 'https://discordapp.com/api/webhooks/1/x' ) );
		$this->assertSame( 'webhook', AdminPage::type_of( 'https://example.com/hook' ) );
	}

	private const SLACK   = 'https://hooks.slack.com/services/T/B/x';
	private const DISCORD = 'https://discord.com/api/webhooks/1/x';

	/**
	 * A webhook of the form.
	 *
	 * @param string $label Its name.
	 * @param string $url   Its URL.
	 * @return array{label: string, url: string}
	 */
	private static function webhook( string $label, string $url ): array {
		return array(
			'label' => $label,
			'url'   => $url,
		);
	}

	/**
	 * A rule of the form.
	 *
	 * @param string $subject   What the subject must contain.
	 * @param int    ...$notify The webhooks to send to.
	 * @return array{subject: string, notify: list<int>}
	 */
	private static function rule( string $subject, int ...$notify ): array {
		return array(
			'subject' => $subject,
			'notify'  => $notify,
		);
	}

	/**
	 * Saves URLs that each get all mail.
	 *
	 * @param string ...$urls The URLs.
	 * @return void
	 */
	private static function save_urls( string ...$urls ): void {
		$webhooks = array();
		foreach ( $urls as $url ) {
			$webhooks[] = self::webhook( '', $url );
		}
		AdminPage::save( $webhooks, array( self::rule( '', ...array_keys( $webhooks ) ) ) );
	}

	/**
	 * The hosts a mail with this subject goes to.
	 *
	 * @param string $subject The subject.
	 * @return list<string>
	 */
	private static function goes_to( string $subject ): array {
		$settings = Settings::load();
		$decision = Rules::evaluate( $settings->rules, new MailMeta( '', array(), $subject ) );
		return array_map(
			static function ( string $name ) use ( $settings ): string {
				return (string) wp_parse_url( (string) $settings->notifiers[ $name ]->url, PHP_URL_HOST );
			},
			$decision->notify
		);
	}

	public function test_saving_stores_notifiers_and_rules_that_name_them(): void {
		$errors  = AdminPage::save(
			array(
				4 => self::webhook( ' ops-slack ', self::SLACK ),
				7 => self::webhook( 'ops-discord', ' ' . self::DISCORD . ' ' ),
			),
			array( self::rule( ' Wordfence ', 4, 7 ), self::rule( 'Contact', 7 ), self::rule( '', 4 ) )
		);
		$slack   = 'slack-' . substr( hash( 'sha256', self::SLACK ), 0, 12 );
		$discord = 'discord-' . substr( hash( 'sha256', self::DISCORD ), 0, 12 );

		$this->assertSame( array(), $errors );
		$this->assertSame(
			array(
				'notifier' => array(
					array(
						'name'  => $slack,
						'type'  => 'slack',
						'url'   => self::SLACK,
						'label' => 'ops-slack',
					),
					array(
						'name'  => $discord,
						'type'  => 'discord',
						'url'   => self::DISCORD,
						'label' => 'ops-discord',
					),
				),
				'rule'     => array(
					array(
						'name'     => 'Wordfence',
						'subject'  => 'Wordfence',
						'notify'   => array( $slack, $discord ),
						'continue' => true,
					),
					array(
						'name'     => 'Contact',
						'subject'  => 'Contact',
						'notify'   => array( $discord ),
						'continue' => true,
					),
					array(
						'name'     => 'all',
						'notify'   => array( $slack ),
						'continue' => true,
					),
				),
			),
			get_option( Settings::OPTION )
		);
		$this->assertSame(
			array(
				$slack   => self::webhook( 'ops-slack', self::SLACK ),
				$discord => self::webhook( 'ops-discord', self::DISCORD ),
			),
			AdminPage::webhooks()
		);
		$this->assertSame(
			array(
				array(
					'subject' => 'Wordfence',
					'notify'  => array( $slack, $discord ),
				),
				array(
					'subject' => 'Contact',
					'notify'  => array( $discord ),
				),
				array(
					'subject' => '',
					'notify'  => array( $slack ),
				),
			),
			AdminPage::rules()
		);
	}

	public function test_each_line_is_a_rule_and_neighbours_with_the_same_webhooks_are_shown_as_one(): void {
		AdminPage::save(
			array( self::webhook( 'a', 'https://a.example.com/hook' ), self::webhook( 'b', 'https://b.example.com/hook' ) ),
			array( self::rule( " Wordfence\r\n\n Backup \nWordfence", 0, 1 ), self::rule( '', 0, 1 ), self::rule( 'Contact', 1 ) )
		);
		$this->assertSame( array( 'Wordfence', 'Backup', 'all', 'Contact' ), array_column( Settings::load()->rules, 'name' ) );
		$names = array_keys( AdminPage::webhooks() );
		$this->assertSame(
			array(
				array(
					'subject' => "Wordfence\nBackup",
					'notify'  => $names,
				),
				array(
					'subject' => '',
					'notify'  => $names,
				),
				array(
					'subject' => 'Contact',
					'notify'  => array( $names[1] ),
				),
			),
			AdminPage::rules()
		);

		$errors = AdminPage::save( array( self::webhook( 'a', 'https://a.example.com/hook' ) ), array( self::rule( "x\ny" ) ) );
		$this->assertCount( 1, $errors );
		$this->assertStringContainsString( 'x, y', $errors[0] );
	}

	public function test_a_mail_goes_to_the_webhooks_of_every_rule_it_matches(): void {
		AdminPage::save(
			array(
				self::webhook( 'a', 'https://a.example.com/hook' ),
				self::webhook( 'b', 'https://b.example.com/hook' ),
				self::webhook( 'c', 'https://c.example.com/hook' ),
			),
			array( self::rule( 'Wordfence', 0 ), self::rule( 'contact', 1 ), self::rule( 'login', 0, 1 ), self::rule( '', 2 ) )
		);
		$this->assertSame( array( 'a.example.com', 'c.example.com' ), self::goes_to( '[Wordfence] scan' ) );
		$this->assertSame( array( 'b.example.com', 'c.example.com' ), self::goes_to( 'New Contact' ) );
		$this->assertSame( array( 'a.example.com', 'b.example.com', 'c.example.com' ), self::goes_to( '[Wordfence] login' ) );
		$this->assertSame( array( 'c.example.com' ), self::goes_to( 'Hello' ) );
	}

	public function test_settings_saved_by_an_older_version_keep_working(): void {
		$old = array(
			'notifier' => array(
				array(
					'name' => 'slack-a',
					'type' => 'slack',
					'url'  => self::SLACK,
				),
				array(
					'name' => 'slack-b',
					'type' => 'slack',
					'url'  => self::SLACK . '2',
				),
			),
			'rule'     => array(
				array(
					'name'    => 'Wordfence',
					'subject' => 'Wordfence',
					'notify'  => array( 'slack-a', 'slack-b' ),
				),
				array(
					'name'    => 'Backup',
					'subject' => 'Backup',
					'notify'  => array( 'slack-a', 'slack-b' ),
				),
			),
			'words'    => array( 'Wordfence', 'Backup' ),
		);
		update_option( Settings::OPTION, $old );
		$this->assertSame( array( 'slack', 'slack-2' ), array_column( AdminPage::webhooks(), 'label' ) );
		$this->assertSame( array( "Wordfence\nBackup" ), array_column( AdminPage::rules(), 'subject' ) );
		$before = self::goes_to( 'backup done' );
		$this->assertCount( 2, $before );

		// Saved again as shown
		$this->assertSame( array(), AdminPage::save( AdminPage::webhooks(), AdminPage::rules() ) );
		$this->assertSame( $before, self::goes_to( 'backup done' ) );
		$this->assertSame( array(), self::goes_to( 'Hello' ) );

		// All mail
		$old['rule'] = array(
			array(
				'name'   => 'all',
				'notify' => array( 'slack-a', 'slack-b' ),
			),
		);
		update_option( Settings::OPTION, $old );
		$this->assertSame( array( '' ), array_column( AdminPage::rules(), 'subject' ) );
	}

	public function test_a_notifier_keeps_its_name_when_others_move_or_go(): void {
		self::save_urls( 'https://a.example.com/hook', 'https://b.example.com/hook' );
		$before = $this->names();
		self::save_urls( 'https://b.example.com/hook', 'https://c.example.com/hook' );
		$after = $this->names();

		$this->assertSame( $before['https://b.example.com/hook'], $after['https://b.example.com/hook'] );
		$this->assertNotContains( $before['https://a.example.com/hook'], $after, 'a removed URL\'s name is not reused' );
	}

	public function test_a_queued_retry_never_goes_to_another_url(): void {
		self::save_urls( 'https://a.example.com/hook', 'https://b.example.com/hook' );
		$a = array_keys( Settings::load()->notifiers )[0];
		RetryQueue::add( $a, new Notification( 'alert', 'Body', '', array(), null, 'all' ), new SendResult( false, 'HTTP 500', true ), 1700000000 );
		$urls = array();
		add_filter(
			'pre_http_request',
			static function ( $pre, array $args, string $url ) use ( &$urls ) {
				$urls[] = $url;
				return array(
					'headers'  => array(),
					'body'     => '',
					'response' => array(
						'code'    => 200,
						'message' => '',
					),
					'cookies'  => array(),
				);
			},
			10,
			3
		);

		self::save_urls( 'https://b.example.com/hook' );
		RetryQueue::run( 1700000060 );

		$this->assertSame( array(), $urls, 'the retry for the removed URL is dropped, not sent to the one now first' );
		$this->assertSame( array(), RetryQueue::entries() );
	}

	public function test_the_same_url_twice_is_kept_once_and_rules_may_name_either(): void {
		AdminPage::save(
			array( self::webhook( 'one', self::SLACK ), self::webhook( 'two', self::SLACK ) ),
			array( self::rule( 'a', 1 ), self::rule( 'b', 0, 1 ) )
		);
		$this->assertSame( array( 'one' ), array_column( AdminPage::webhooks(), 'label' ) );
		$names = array_keys( AdminPage::webhooks() );
		$this->assertSame( array( $names ), array_column( AdminPage::rules(), 'notify' ) );
	}

	public function test_a_webhook_without_a_name_gets_its_type_and_equal_names_a_number(): void {
		AdminPage::save(
			array( self::webhook( '', self::SLACK ), self::webhook( 'slack', self::DISCORD ), self::webhook( '', self::SLACK . '2' ) ),
			array( self::rule( '', 0 ) )
		);
		$this->assertSame( array( 'slack', 'slack-2', 'slack-3' ), array_column( AdminPage::webhooks(), 'label' ) );
	}

	/**
	 * The stored notifiers' names by URL.
	 *
	 * @return array<string, string>
	 */
	private function names(): array {
		$names = array();
		foreach ( Settings::load()->notifiers as $name => $notifier ) {
			$names[ (string) $notifier->url ] = (string) $name;
		}
		return $names;
	}

	public function test_what_is_left_out_is_reported_and_the_rule_stays(): void {
		$errors = AdminPage::save(
			array( self::webhook( 'x', 'not a url' ), self::webhook( 'nowhere', ' ' ), self::webhook( 'ok', 'https://example.com/hook' ) ),
			array( self::rule( 'first', 0 ), self::rule( 'second', 0, 2 ), self::rule( 'third', 9 ) )
		);
		$this->assertCount( 4, $errors );
		$this->assertStringContainsString( 'not a url', $errors[0] );
		$this->assertStringContainsString( 'nowhere', $errors[1] );
		$this->assertStringContainsString( 'first', $errors[2] );
		$this->assertStringContainsString( 'third', $errors[3] );
		$this->assertSame( array( 'https://example.com/hook' ), array_column( AdminPage::webhooks(), 'url' ) );
		$this->assertSame( array( 'first', 'second', 'third' ), array_column( AdminPage::rules(), 'subject' ) );
		$this->assertSame( array(), self::goes_to( 'first' ) );
		$this->assertSame( array( 'example.com' ), self::goes_to( 'second' ) );
	}

	public function test_blank_rows_are_left_out_without_a_word(): void {
		$this->assertSame( array(), AdminPage::save( array( self::webhook( '', ' ' ) ), array( self::rule( '', 0 ), self::rule( ' ' ) ) ) );
		$this->assertSame( array(), AdminPage::webhooks() );
		$this->assertSame( array(), AdminPage::rules() );
	}

	public function test_webhooks_without_a_rule_are_reported(): void {
		$errors = AdminPage::save( array( self::webhook( 'a', self::SLACK ) ), array() );
		$this->assertCount( 1, $errors );
		$this->assertStringContainsString( 'no rule', $errors[0] );
	}

	public function test_send_test_reports_each_url(): void {
		AdminPage::save(
			array( self::webhook( 'ops', self::SLACK ), self::webhook( '', 'https://example.com/hook' ) ),
			array( self::rule( 'never matches', 0 ) )
		);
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
		$this->assertStringContainsString( 'ops (hooks.slack.com)', $lines[0]['message'] );
		$this->assertFalse( $lines[1]['ok'] );
		$this->assertStringContainsString( 'HTTP 404', $lines[1]['message'] );
	}

	public function test_the_page_shows_the_saved_values(): void {
		$admin = self::factory()->user->create( array( 'role' => 'administrator' ) );
		$this->assertIsInt( $admin );
		wp_set_current_user( $admin );
		AdminPage::save(
			array( self::webhook( 'ops', self::SLACK ), self::webhook( 'a "b" <c>', 'https://example.com/hook' ) ),
			array( self::rule( 'Wordfence', 1 ) )
		);
		$html = self::page();
		$this->assertStringContainsString( 'name="_wpnonce"', $html );
		$this->assertStringContainsString( 'name="noroshi_webhooks[1][url]" value="https://example.com/hook"', $html );
		$this->assertStringContainsString( 'value="a &quot;b&quot; &lt;c&gt;"', $html );
		$this->assertStringContainsString( '>Wordfence</textarea>', $html );
		$this->assertMatchesRegularExpression( '/name="noroshi_rules\[0\]\[notify\]\[\]" value="0">/', $html );
		$this->assertMatchesRegularExpression( '/name="noroshi_rules\[0\]\[notify\]\[\]" value="1"\s+checked=/', $html );
		$this->assertStringNotContainsString( 'noroshi_webhooks[2]', $html );
		$this->assertStringContainsString( 'aria-label="Remove webhook ops" data-tip="Remove"', $html );
	}

	public function test_the_page_starts_with_a_webhook_and_a_rule_that_sends_all_mail_to_it(): void {
		$admin = self::factory()->user->create( array( 'role' => 'administrator' ) );
		$this->assertIsInt( $admin );
		wp_set_current_user( $admin );
		$html = self::page();
		$this->assertStringContainsString( 'name="noroshi_webhooks[0][url]" value=""', $html );
		$this->assertStringContainsString( 'name="noroshi_rules[0][subject]"', $html );
		$this->assertMatchesRegularExpression( '/name="noroshi_rules\[0\]\[notify\]\[\]" value="0"\s+checked=/', $html );
	}

	/**
	 * The page's HTML.
	 *
	 * @return string
	 */
	private static function page(): string {
		ob_start();
		AdminPage::render();
		return (string) ob_get_clean();
	}
}
