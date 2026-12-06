<?php
/**
 * Rule matching, against the shared fixtures and on its own.
 *
 * @package Noroshi
 */

namespace Noroshi\Tests;

use Noroshi\Issues;
use Noroshi\MailMeta;
use Noroshi\Rule;
use Noroshi\Rules;
use PHPUnit\Framework\TestCase;

/**
 * @phpstan-type FixtureMail array{from: string, to?: list<string>, subject: string, mailbox?: string|null}
 * @phpstan-type FixtureExpect array{rules: list<string>, notify: list<string>, delete: string|null}
 */
final class RulesTest extends TestCase {

	/**
	 * Every case of `fixtures/rules/*.json`.
	 *
	 * @return array<string, array{list<array<string, mixed>>, FixtureMail, FixtureExpect}>
	 */
	public static function shared_fixtures(): array {
		$files = glob( dirname( __DIR__, 3 ) . '/fixtures/rules/*.json' );
		self::assertNotEmpty( $files, 'no rule fixtures found' );
		$cases = array();
		foreach ( (array) $files as $file ) {
			/**
			 * The fixture file.
			 *
			 * @var array{config: array{rule: list<array<string, mixed>>}, cases: list<array{name: string, mail: FixtureMail, expect: FixtureExpect}>} $fixture
			 */
			$fixture = json_decode( (string) file_get_contents( $file ), true );
			foreach ( $fixture['cases'] as $case ) {
				$cases[ basename( $file ) . ': ' . $case['name'] ] = array( $fixture['config']['rule'], $case['mail'], $case['expect'] );
			}
		}
		return $cases;
	}

	/**
	 * @dataProvider shared_fixtures
	 *
	 * @param list<array<string, mixed>> $rule_config The fixture's `config.rule`.
	 * @param FixtureMail                $mail        The case's mail.
	 * @param FixtureExpect              $expect      The expected decision.
	 */
	public function test_shared_fixture( array $rule_config, array $mail, array $expect ): void {
		$rules = array_map( array( self::class, 'rule' ), $rule_config );
		$meta  = new MailMeta( $mail['from'], $mail['to'] ?? array(), $mail['subject'], $mail['mailbox'] ?? null );

		$got = Rules::evaluate( $rules, $meta );

		$this->assertSame( $expect['rules'], $got->rules );
		$this->assertSame( $expect['notify'], $got->notify );
		$this->assertSame( $expect['delete'], $got->delete );
	}

	public function test_a_regex_may_contain_slashes(): void {
		$rule = self::rule(
			array(
				'name'          => 'path',
				'subject_regex' => '^/var/(log|backups)/',
				'notify'        => array(),
			)
		);
		$this->assertTrue( $rule->matches( new MailMeta( '', array(), '/var/backups/ failed' ) ) );
		$this->assertFalse( $rule->matches( new MailMeta( '', array(), '/tmp/x' ) ) );
	}

	public function test_a_regex_is_case_sensitive_unless_it_says_otherwise(): void {
		$plain = self::rule(
			array(
				'name'          => 'r',
				'subject_regex' => 'Alert',
				'notify'        => array(),
			)
		);
		$i     = self::rule(
			array(
				'name'          => 'r',
				'subject_regex' => '(?i)alert',
				'notify'        => array(),
			)
		);
		$mail  = new MailMeta( '', array(), 'ALERT' );
		$this->assertFalse( $plain->matches( $mail ) );
		$this->assertTrue( $i->matches( $mail ) );
	}

	public function test_a_regex_matches_characters_not_bytes(): void {
		$rule = self::rule(
			array(
				'name'          => 'r',
				'subject_regex' => '^.{6}$',
				'notify'        => array(),
			)
		);
		$this->assertTrue( $rule->matches( new MailMeta( '', array(), '不正ログイン' ) ) );
	}

	public function test_subject_regex_wins_over_subject(): void {
		$rule = self::rule(
			array(
				'name'          => 'r',
				'subject'       => 'a',
				'subject_regex' => 'b',
				'notify'        => array(),
			)
		);
		$this->assertFalse( $rule->matches( new MailMeta( '', array(), 'a' ) ) );
		$this->assertTrue( $rule->matches( new MailMeta( '', array(), 'b' ) ) );
	}

	/**
	 * @requires extension mbstring
	 */
	public function test_text_conditions_ignore_case_beyond_ascii(): void {
		$rule = self::rule(
			array(
				'name'    => 'r',
				'subject' => 'Ärger',
				'notify'  => array(),
			)
		);
		$this->assertTrue( $rule->matches( new MailMeta( '', array(), 'GROSSER ÄRGER' ) ) );
	}

	/**
	 * @return array<string, array{array<string, mixed>, string}>
	 */
	public static function invalid_rules(): array {
		return array(
			'no name'          => array( array( 'notify' => array() ), 'rule: `name` is required' ),
			'no notify'        => array( array( 'name' => 'r' ), 'rule "r": `notify` must be a list of notifier names' ),
			'notify not names' => array(
				array(
					'name'   => 'r',
					'notify' => array( 1 ),
				),
				'rule "r": `notify` must be a list of notifier names',
			),
			'empty condition'  => array(
				array(
					'name'   => 'r',
					'from'   => '',
					'notify' => array(),
				),
				'rule "r": `from` is empty (it would match everything; remove it instead)',
			),
			'bad regex'        => array(
				array(
					'name'          => 'r',
					'subject_regex' => '(',
					'notify'        => array(),
				),
				'rule "r": `subject_regex` is not a valid regex',
			),
			'unknown delete'   => array(
				array(
					'name'   => 'r',
					'notify' => array(),
					'delete' => 'shred',
				),
				'rule "r": `delete` must be "trash" or "expunge"',
			),
		);
	}

	/**
	 * @dataProvider invalid_rules
	 *
	 * @param array<string, mixed> $config  A rule as configured.
	 * @param string               $message The expected problem.
	 */
	public function test_invalid_rules_are_rejected( array $config, string $message ): void {
		$issues = new Issues();
		$this->assertNull( Rule::from_array( $config, $issues ) );
		$this->assertSame( array( $message ), $issues->all() );
	}

	public function test_every_problem_of_a_rule_is_reported(): void {
		$issues = new Issues();
		Rule::from_array(
			array(
				'name'          => 'r',
				'from'          => '',
				'subject_regex' => '(',
			),
			$issues
		);
		$this->assertSame(
			array(
				'rule "r": `notify` must be a list of notifier names',
				'rule "r": `from` is empty (it would match everything; remove it instead)',
				'rule "r": `subject_regex` is not a valid regex',
			),
			$issues->all()
		);
	}

	/**
	 * A rule that must be valid.
	 *
	 * @param array<mixed> $config A rule as configured.
	 */
	private static function rule( array $config ): Rule {
		$issues = new Issues();
		$rule   = Rule::from_array( $config, $issues );
		self::assertSame( array(), $issues->all() );
		self::assertNotNull( $rule );
		return $rule;
	}
}
