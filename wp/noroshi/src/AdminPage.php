<?php
/**
 * Settings → noroshi.
 *
 * @package Noroshi
 */

namespace Noroshi;

/**
 * The settings page: webhook URLs (Slack and Discord are recognised by their
 * URL, others get the generic webhook body) and the subject words that pick
 * the mail to forward (none: all mail). Stored as the notifier and rule
 * tables of config.md, plus the words as typed. Administrators only.
 *
 * A notifier is named after its URL, so the name a queued retry holds can
 * never come to mean another URL when URLs are reordered or removed.
 */
final class AdminPage {

	/**
	 * The page slug.
	 */
	public const SLUG = 'noroshi';

	/**
	 * Hooks the page and its form handlers.
	 *
	 * @return void
	 */
	public static function register(): void {
		add_action( 'admin_menu', array( self::class, 'menu' ) );
		add_action( 'admin_post_noroshi_save', array( self::class, 'handle_save' ) );
		add_action( 'admin_post_noroshi_test', array( self::class, 'handle_test' ) );
	}

	/**
	 * Adds Settings → noroshi.
	 *
	 * @return void
	 */
	public static function menu(): void {
		add_options_page( 'noroshi', 'noroshi', 'manage_options', self::SLUG, array( self::class, 'render' ) );
	}

	/**
	 * The notifier type for a webhook URL.
	 *
	 * @param string $url The URL.
	 * @return string
	 */
	public static function type_of( string $url ): string {
		$host = wp_parse_url( $url, PHP_URL_HOST );
		$path = wp_parse_url( $url, PHP_URL_PATH );
		$host = is_string( $host ) ? strtolower( $host ) : '';
		$path = is_string( $path ) ? $path : '';
		if ( 'hooks.slack.com' === $host ) {
			return 'slack';
		}
		if ( in_array( $host, array( 'discord.com', 'discordapp.com', 'ptb.discord.com', 'canary.discord.com' ), true ) && 0 === strpos( $path, '/api/webhooks/' ) ) {
			return 'discord';
		}
		return 'webhook';
	}

	/**
	 * The notifier name for a webhook URL: its type and a hash of the URL.
	 *
	 * @param string $url The URL.
	 * @return string
	 */
	public static function name_of( string $url ): string {
		return self::type_of( $url ) . '-' . substr( hash( 'sha256', $url ), 0, 12 );
	}

	/**
	 * Stores the form's values; returns what was left out and why.
	 *
	 * @param string $urls  Webhook URLs, one per line.
	 * @param string $words Subject words, one per line.
	 * @return list<string>
	 */
	public static function save( string $urls, string $words ): array {
		$errors    = array();
		$notifiers = array();
		foreach ( self::lines( $urls ) as $url ) {
			$config = array(
				'name' => self::name_of( $url ),
				'type' => self::type_of( $url ),
				'url'  => $url,
			);
			if ( null === Notifier::from_array( $config, new Issues() ) ) {
				/* translators: %s: the line as typed */
				$errors[] = sprintf( __( 'Not an http or https URL, left out: %s', 'noroshi' ), $url );
				continue;
			}
			$notifiers[ $config['name'] ] = $config;
		}
		$notifiers = array_values( $notifiers );

		$words = self::lines( $words );
		$names = array_column( $notifiers, 'name' );
		$rules = array();
		if ( array() !== $names ) {
			foreach ( $words as $word ) {
				$rules[] = array(
					'name'    => $word,
					'subject' => $word,
					'notify'  => $names,
				);
			}
			if ( array() === $words ) {
				$rules[] = array(
					'name'   => 'all',
					'notify' => $names,
				);
			}
		}

		update_option(
			Settings::OPTION,
			array(
				'notifier' => $notifiers,
				'rule'     => $rules,
				'words'    => $words,
			),
			false
		);
		return $errors;
	}

	/**
	 * The stored webhook URLs.
	 *
	 * @return list<string>
	 */
	public static function urls(): array {
		return array_values(
			array_map(
				static function ( Notifier $n ): string {
					return (string) $n->url;
				},
				Settings::load()->notifiers
			)
		);
	}

	/**
	 * The stored subject words.
	 *
	 * @return list<string>
	 */
	public static function words(): array {
		$stored = get_option( Settings::OPTION, array() );
		$words  = is_array( $stored ) && is_array( $stored['words'] ?? null ) ? $stored['words'] : array();
		return array_values( array_filter( $words, 'is_string' ) );
	}

	/**
	 * Sends a test notification to every URL.
	 *
	 * @return list<array{ok: bool, message: string}>
	 */
	public static function send_test(): array {
		$email = get_option( 'admin_email' );
		$date  = wp_date( DATE_RFC3339 );
		$n     = new Notification(
			__( 'noroshi test', 'noroshi' ),
			/* translators: 1: site name, 2: site URL */
			sprintf( __( 'A test notification from %1$s (%2$s).', 'noroshi' ), get_bloginfo( 'name' ), home_url() ),
			is_string( $email ) ? $email : '',
			array(),
			false === $date ? null : $date,
			''
		);
		$sender = Sender::wordpress();
		$lines  = array();
		foreach ( Settings::load()->notifiers as $notifier ) {
			$host    = wp_parse_url( (string) $notifier->url, PHP_URL_HOST );
			$where   = $notifier->type . ' (' . ( is_string( $host ) ? $host : '' ) . ')';
			$result  = $sender->send( $notifier, $n );
			$lines[] = array(
				'ok'      => $result->ok,
				/* translators: 1: notifier type and host, 2: the error */
				'message' => $result->ok ? sprintf( __( '%s: sent', 'noroshi' ), $where ) : sprintf( __( '%1$s: failed, %2$s', 'noroshi' ), $where, (string) $result->error ),
			);
		}
		return $lines;
	}

	/**
	 * The save form's handler.
	 *
	 * @return void
	 */
	public static function handle_save(): void {
		self::check();
		check_admin_referer( 'noroshi_save' );
		$urls  = isset( $_POST['noroshi_urls'] ) && is_string( $_POST['noroshi_urls'] ) ? sanitize_textarea_field( wp_unslash( $_POST['noroshi_urls'] ) ) : '';
		$words = isset( $_POST['noroshi_words'] ) && is_string( $_POST['noroshi_words'] ) ? sanitize_textarea_field( wp_unslash( $_POST['noroshi_words'] ) ) : '';
		$lines = array(
			array(
				'ok'      => true,
				'message' => __( 'Settings saved.', 'noroshi' ),
			),
		);
		foreach ( self::save( $urls, $words ) as $error ) {
			$lines[] = array(
				'ok'      => false,
				'message' => $error,
			);
		}
		self::back( $lines );
	}

	/**
	 * The test button's handler.
	 *
	 * @return void
	 */
	public static function handle_test(): void {
		self::check();
		check_admin_referer( 'noroshi_test' );
		$lines = self::send_test();
		if ( array() === $lines ) {
			$lines[] = array(
				'ok'      => false,
				'message' => __( 'Add a webhook URL first.', 'noroshi' ),
			);
		}
		self::back( $lines );
	}

	/**
	 * The page.
	 *
	 * @return void
	 */
	public static function render(): void {
		if ( ! current_user_can( 'manage_options' ) ) {
			return;
		}
		$key   = self::notice_key();
		$lines = get_transient( $key );
		delete_transient( $key );
		$post = admin_url( 'admin-post.php' );
		?>
		<div class="wrap">
			<h1>noroshi</h1>
			<?php foreach ( is_array( $lines ) ? $lines : array() as $line ) : ?>
				<?php
				if ( ! is_array( $line ) ) {
					continue;
				}
				?>
				<div class="notice <?php echo ! empty( $line['ok'] ) ? 'notice-success' : 'notice-error'; ?>"><p><?php echo esc_html( is_string( $line['message'] ?? null ) ? $line['message'] : '' ); ?></p></div>
			<?php endforeach; ?>
			<form method="post" action="<?php echo esc_url( $post ); ?>">
				<input type="hidden" name="action" value="noroshi_save">
				<?php wp_nonce_field( 'noroshi_save' ); ?>
				<table class="form-table" role="presentation">
					<tr>
						<th scope="row"><label for="noroshi_urls"><?php esc_html_e( 'Webhook URLs', 'noroshi' ); ?></label></th>
						<td>
							<textarea id="noroshi_urls" name="noroshi_urls" rows="4" class="large-text code"><?php echo esc_textarea( implode( "\n", self::urls() ) ); ?></textarea>
							<p class="description"><?php esc_html_e( 'One per line. Slack and Discord webhooks are recognised by their URL; any other URL receives JSON.', 'noroshi' ); ?></p>
						</td>
					</tr>
					<tr>
						<th scope="row"><label for="noroshi_words"><?php esc_html_e( 'Subject contains', 'noroshi' ); ?></label></th>
						<td>
							<textarea id="noroshi_words" name="noroshi_words" rows="4" class="large-text"><?php echo esc_textarea( implode( "\n", self::words() ) ); ?></textarea>
							<p class="description"><?php esc_html_e( 'One per line, case-insensitive. Mail whose subject contains any of them is forwarded. Empty: all mail.', 'noroshi' ); ?></p>
						</td>
					</tr>
				</table>
				<?php submit_button( __( 'Save', 'noroshi' ), 'primary', 'submit', false ); ?>
			</form>
			<form method="post" action="<?php echo esc_url( $post ); ?>" style="margin-top: 1em">
				<input type="hidden" name="action" value="noroshi_test">
				<?php wp_nonce_field( 'noroshi_test' ); ?>
				<?php submit_button( __( 'Send test', 'noroshi' ), 'secondary', 'submit', false ); ?>
			</form>
		</div>
		<?php
	}

	/**
	 * Stops unless the user is an administrator.
	 *
	 * @return void
	 */
	private static function check(): void {
		if ( ! current_user_can( 'manage_options' ) ) {
			wp_die( esc_html__( 'Sorry, you are not allowed to manage options for this site.', 'noroshi' ), 403 );
		}
	}

	/**
	 * Shows `$lines` on the page after the redirect.
	 *
	 * @param list<array{ok: bool, message: string}> $lines The notices.
	 * @return void
	 */
	private static function back( array $lines ): void {
		set_transient( self::notice_key(), $lines, 60 );
		wp_safe_redirect( admin_url( 'options-general.php?page=' . self::SLUG ) );
		exit;
	}

	/**
	 * The transient for the current user's notices.
	 *
	 * @return string
	 */
	private static function notice_key(): string {
		return 'noroshi_notice_' . get_current_user_id();
	}

	/**
	 * Non-empty trimmed lines.
	 *
	 * @param string $text The text.
	 * @return list<string>
	 */
	private static function lines( string $text ): array {
		$out = array();
		foreach ( explode( "\n", str_replace( "\r", "\n", $text ) ) as $line ) {
			$line = trim( $line );
			if ( '' !== $line ) {
				$out[] = $line;
			}
		}
		return $out;
	}
}
