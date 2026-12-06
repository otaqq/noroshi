<?php
/**
 * Catching mail and sending the notifications.
 *
 * @package Noroshi
 */

namespace Noroshi;

/**
 * Sees every wp_mail() call through the `wp_mail` filter, matches it against
 * the rules and keeps the notifications to send on `shutdown`, after the
 * response has gone to the visitor. Mail itself is never changed or stopped.
 */
final class Collector {

	/**
	 * Delivers the notifications.
	 *
	 * @var Sender
	 */
	private $sender;

	/**
	 * Notifications waiting for `shutdown`.
	 *
	 * @var list<array{notifier: Notifier, rule: string, notification: Notification}>
	 */
	private $pending = array();

	/**
	 * Whether `shutdown` is hooked.
	 *
	 * @var bool
	 */
	private $hooked = false;

	/**
	 * A collector that delivers through `$sender`.
	 *
	 * @param Sender $sender Delivers the notifications.
	 */
	public function __construct( Sender $sender ) {
		$this->sender = $sender;
	}

	/**
	 * Hooks into wp_mail(), as the last filter so other plugins' changes are seen.
	 *
	 * @return void
	 */
	public function register(): void {
		add_filter( 'wp_mail', array( $this, 'on_wp_mail' ), PHP_INT_MAX );
	}

	/**
	 * The `wp_mail` filter: collects, and returns the arguments unchanged.
	 *
	 * @param mixed $atts The arguments of wp_mail().
	 * @return mixed
	 */
	public function on_wp_mail( $atts ) {
		if ( is_array( $atts ) ) {
			try {
				$this->collect( $atts );
			} catch ( \Throwable $e ) {
				// Mail must go out whatever happens here.
				unset( $e );
			}
		}
		return $atts;
	}

	/**
	 * Matches one mail against the rules and keeps its notifications.
	 *
	 * @param array<mixed> $atts The arguments of wp_mail().
	 * @return void
	 */
	public function collect( array $atts ): void {
		$settings = Settings::load();
		if ( array() === $settings->rules ) {
			return;
		}
		$mail = WpMail::parse( $atts );
		// wp_mail() passes the From header, or its default, through these filters.
		// phpcs:disable WordPress.NamingConventions.PrefixAllGlobals.NonPrefixedHooknameFound -- WordPress's own filters
		$from = apply_filters( 'wp_mail_from', $mail->from ?? self::default_from() );
		$from = is_string( $from ) ? $from : '';
		$type = apply_filters( 'wp_mail_content_type', $mail->content_type ?? 'text/plain' );
		// phpcs:enable
		$body = is_string( $type ) && 0 === stripos( $type, 'text/html' ) ? Html::to_text( $mail->message ) : Html::normalize( $mail->message );

		$decision = Rules::evaluate( $settings->rules, new MailMeta( $from, $mail->to, $mail->subject ) );
		$date     = wp_date( DATE_RFC3339 );
		foreach ( $decision->notify as $name ) {
			if ( ! isset( $settings->notifiers[ $name ] ) ) {
				continue;
			}
			$rule            = self::rule_for( $settings->rules, $decision, $name );
			$this->pending[] = array(
				'notifier'     => $settings->notifiers[ $name ],
				'rule'         => $rule,
				'notification' => new Notification( $mail->subject, $body, $from, $mail->to, false === $date ? null : $date, $rule ),
			);
		}
		if ( array() !== $this->pending && ! $this->hooked ) {
			add_action( 'shutdown', array( $this, 'on_shutdown' ), PHP_INT_MAX );
			$this->hooked = true;
		}
	}

	/**
	 * Ends the response, then sends.
	 *
	 * @return void
	 */
	public function on_shutdown(): void {
		ignore_user_abort( true );
		if ( function_exists( 'fastcgi_finish_request' ) ) {
			fastcgi_finish_request();
		} elseif ( function_exists( 'litespeed_finish_request' ) ) {
			litespeed_finish_request();
		}
		$this->flush();
	}

	/**
	 * Sends what is pending, once each; failures that may pass go to the retry queue.
	 *
	 * @return list<array{notifier: string, rule: string, notification: Notification, result: SendResult}>
	 */
	public function flush(): array {
		$pending       = $this->pending;
		$this->pending = array();
		$results       = array();
		foreach ( $pending as $p ) {
			$result = $this->sender->send( $p['notifier'], $p['notification'] );
			RetryQueue::add( $p['notifier']->name, $p['notification'], $result, time() );
			$results[] = array(
				'notifier'     => $p['notifier']->name,
				'rule'         => $p['rule'],
				'notification' => $p['notification'],
				'result'       => $result,
			);
		}
		return $results;
	}

	/**
	 * The first matching rule that lists `$notifier`, as the watcher names it.
	 *
	 * @param Rule[]   $rules    All rules.
	 * @param Decision $decision The matching rules.
	 * @param string   $notifier The notifier.
	 * @return string
	 */
	private static function rule_for( array $rules, Decision $decision, string $notifier ): string {
		foreach ( $decision->rules as $name ) {
			foreach ( $rules as $rule ) {
				if ( $rule->name === $name && in_array( $notifier, $rule->notify, true ) ) {
					return $name;
				}
			}
		}
		return '';
	}

	/**
	 * WordPress's default From address: wordpress@ and the site's host without www.
	 *
	 * @return string
	 */
	private static function default_from(): string {
		$host = wp_parse_url( network_home_url(), PHP_URL_HOST );
		if ( ! is_string( $host ) ) {
			return '';
		}
		return 'wordpress@' . ( 0 === strpos( $host, 'www.' ) ? substr( $host, 4 ) : $host );
	}
}
