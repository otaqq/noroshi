<?php
/**
 * Settings → noroshi.
 *
 * @package Noroshi
 */

namespace Noroshi;

/**
 * The settings page: webhooks (Slack and Discord are recognised by their URL,
 * others get the generic webhook body), and rules that name the webhooks to
 * send the mail with a subject to. Stored as the notifier and rule tables of
 * config.md. Administrators only.
 *
 * A notifier is named after its URL, so the name a queued retry holds can
 * never come to mean another URL when webhooks are edited, reordered or
 * removed; what the page calls it is its `label`.
 */
final class AdminPage {

	/**
	 * The page slug.
	 */
	public const SLUG = 'noroshi';

	/**
	 * The page's style: boxes for the rows and the icon buttons' tooltips.
	 */
	private const STYLE = '.noroshi-row{display:flex;flex-wrap:wrap;gap:.5em 1em;align-items:flex-end;max-width:60em;margin:0 0 .5em;padding:.75em 1em;background:#fff;border:1px solid #c3c4c7}'
		. '.noroshi-field{flex:1 1 12em}'
		. '.noroshi-wide{flex:3 1 24em}'
		. '.noroshi-field label,.noroshi-field legend{display:block;margin-bottom:.25em;font-weight:600}'
		. '.noroshi-field input[type=text],.noroshi-field textarea{width:100%}'
		. '.noroshi-field .noroshi-choice{margin:.5em 0;font-weight:400}'
		. 'fieldset.noroshi-field{align-self:flex-start}'
		. '.noroshi-icon{position:relative}'
		. '.noroshi-icon .dashicons{vertical-align:middle}'
		. '.noroshi-icon:hover::after,.noroshi-icon:focus-visible::after{content:attr(data-tip);position:absolute;right:0;bottom:100%;margin-bottom:.25em;padding:0 .6em;background:#1d2327;color:#fff;border-radius:3px;white-space:nowrap;z-index:1}'
		. '.noroshi-add::after{right:auto!important;left:0}';

	/**
	 * + adds an empty row and − removes one; every rule offers the webhooks now
	 * on the page, under the names now typed. Save stores what is on the page.
	 */
	private const SCRIPT = <<<'JS'
	( function () {
		var webhooks = document.getElementById( 'noroshi-webhooks' );
		var rules = document.getElementById( 'noroshi-rules' );

		function fill( template, index ) {
			return document.getElementById( template ).innerHTML.replace( /__index__/g, index );
		}

		function sync() {
			Array.from( rules.children ).forEach( function ( rule ) {
				var choices = rule.querySelector( '.noroshi-choices' );
				var before = {};
				Array.from( choices.children ).forEach( function ( choice ) {
					before[ choice.dataset.webhook ] = choice;
					choice.remove();
				} );
				Array.from( webhooks.children ).forEach( function ( webhook, at ) {
					var index = webhook.dataset.index;
					if ( before[ index ] ) {
						choices.append( before[ index ] );
					} else {
						choices.insertAdjacentHTML( 'beforeend', fill( 'noroshi-new-choice', rule.dataset.index ).replace( /__webhook__/g, index ) );
					}
					choices.lastElementChild.querySelector( 'span' ).textContent = webhook.querySelector( 'input' ).value.trim() || webhooks.dataset.unnamed + ' ' + ( at + 1 );
				} );
			} );
		}

		[ webhooks, rules ].forEach( function ( list ) {
			var add = document.getElementById( list.id + '-add' );
			var next = list.children.length;
			add.addEventListener( 'click', function () {
				list.insertAdjacentHTML( 'beforeend', fill( list.id + '-new', String( next++ ) ) );
				sync();
				list.lastElementChild.querySelector( 'input[type=text], textarea' ).focus();
			} );
			list.addEventListener( 'click', function ( event ) {
				var button = event.target.closest( '.noroshi-remove' );
				if ( button ) {
					button.closest( '.noroshi-row' ).remove();
					sync();
					add.focus();
				}
			} );
		} );
		webhooks.addEventListener( 'input', sync );
		sync();
	} )();
	JS;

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
	 * Stores the form; returns what was left out and which rules send nothing.
	 * Rows left blank are not worth a word.
	 *
	 * @param array<int|string, array{label: string, url: string}>   $webhooks The webhooks, by what the rules call them.
	 * @param list<array{subject: string, notify: list<int|string>}> $rules    Texts of which the subject must contain one, one per line (none: all mail), and the webhooks to send to.
	 * @return list<string>
	 */
	public static function save( array $webhooks, array $rules ): array {
		$errors    = array();
		$notifiers = array();
		$names     = array();
		foreach ( $webhooks as $key => $row ) {
			$url   = trim( $row['url'] );
			$label = trim( $row['label'] );
			if ( '' === $url ) {
				if ( '' !== $label ) {
					/* translators: %s: the webhook's name as typed */
					$errors[] = sprintf( __( 'No webhook URL, left out: %s', 'noroshi' ), $label );
				}
				continue;
			}
			$config = self::notifier_for( $url );
			if ( null === $config ) {
				/* translators: %s: the URL as typed */
				$errors[] = sprintf( __( 'Not an http or https URL, left out: %s', 'noroshi' ), $url );
				continue;
			}
			$names[ $key ] = $config['name'];
			if ( ! isset( $notifiers[ $config['name'] ] ) ) {
				$config['label']              = self::unused_label( '' === $label ? $config['type'] : $label, array_column( $notifiers, 'label' ) );
				$notifiers[ $config['name'] ] = $config;
			}
		}//end foreach

		$stored = array();
		foreach ( $rules as $row ) {
			$subjects = self::lines( $row['subject'] );
			$notify   = array_values( array_unique( array_intersect_key( $names, array_flip( $row['notify'] ) ) ) );
			$stored   = array_merge( $stored, self::rules_for( $subjects, $notify ) );
			if ( array() === $notify && array() !== $subjects ) {
				/* translators: %s: the texts the rule looks for in the subject, comma-separated */
				$errors[] = sprintf( __( 'No webhook chosen, so nothing is sent for: %s', 'noroshi' ), implode( ', ', $subjects ) );
			}
		}
		if ( array() !== $notifiers && array() === $stored ) {
			$errors[] = __( 'There is no rule yet, so nothing is sent. Add one.', 'noroshi' );
		}
		update_option(
			Settings::OPTION,
			array(
				'notifier' => array_values( $notifiers ),
				'rule'     => $stored,
			),
			false
		);
		return $errors;
	}

	/**
	 * The notifier table for a webhook URL; null when it is not one.
	 *
	 * @param string $url The URL.
	 * @return array{name: string, type: string, url: string}|null
	 */
	private static function notifier_for( string $url ): ?array {
		$config = array(
			'name' => self::name_of( $url ),
			'type' => self::type_of( $url ),
			'url'  => $url,
		);
		return null === Notifier::from_array( $config, new Issues() ) ? null : $config;
	}

	/**
	 * The rule tables of one rule of the form: one per text, or one for all mail.
	 * Each has `continue`, so a mail reaches the webhooks of all rules it matches
	 * and not only of the first.
	 *
	 * @param string[] $subjects Texts of which the subject must contain one.
	 * @param string[] $notify   The names of the notifiers to send to.
	 * @return list<array<string, mixed>>
	 */
	private static function rules_for( array $subjects, array $notify ): array {
		$out = array();
		foreach ( $subjects as $subject ) {
			$out[] = array(
				'name'     => $subject,
				'subject'  => $subject,
				'notify'   => $notify,
				'continue' => true,
			);
		}
		if ( array() === $subjects && array() !== $notify ) {
			$out[] = array(
				'name'     => 'all',
				'notify'   => $notify,
				'continue' => true,
			);
		}
		return $out;
	}

	/**
	 * Non-empty trimmed lines, each once.
	 *
	 * @param string $text The text.
	 * @return list<string>
	 */
	private static function lines( string $text ): array {
		$lines = array_map( 'trim', explode( "\n", str_replace( "\r", "\n", $text ) ) );
		return array_values( array_unique( array_diff( $lines, array( '' ) ) ) );
	}

	/**
	 * The label, with a number after it when it is taken.
	 *
	 * @param string   $label The label.
	 * @param string[] $used  Those taken.
	 * @return string
	 */
	private static function unused_label( string $label, array $used ): string {
		$out = $label;
		$i   = 1;
		while ( in_array( $out, $used, true ) ) {
			++$i;
			$out = "$label-$i";
		}
		return $out;
	}

	/**
	 * The stored webhooks by notifier name, each with a label; 0.1.x stored none.
	 *
	 * @return array<string, array{label: string, url: string}>
	 */
	public static function webhooks(): array {
		$labels = array();
		foreach ( self::stored( 'notifier' ) as $entry ) {
			if ( is_string( $entry['name'] ?? null ) && is_string( $entry['label'] ?? null ) ) {
				$labels[ $entry['name'] ] = $entry['label'];
			}
		}
		$out = array();
		foreach ( Settings::load()->notifiers as $name => $notifier ) {
			$out[ $name ] = array(
				'label' => self::unused_label( $labels[ $name ] ?? $notifier->type, array_column( $out, 'label' ) ),
				'url'   => (string) $notifier->url,
			);
		}
		return $out;
	}

	/**
	 * The stored rules as the page shows them, with the texts as typed
	 * (`Settings` has them prepared for matching). Neighbours that send to the
	 * same webhooks are one rule; one for all mail stays on its own, as it has no
	 * line to add.
	 *
	 * @return list<array{subject: string, notify: list<string>}>
	 */
	public static function rules(): array {
		$out  = array();
		$last = null;
		$text = '';
		foreach ( self::stored( 'rule' ) as $entry ) {
			$subject = is_string( $entry['subject'] ?? null ) ? $entry['subject'] : '';
			$notify  = is_array( $entry['notify'] ?? null ) ? array_values( array_filter( $entry['notify'], 'is_string' ) ) : array();
			$sorted  = $notify;
			sort( $sorted );
			$kind = array( '' === $subject, $sorted );
			if ( $kind === $last ) {
				array_pop( $out );
				$subject = '' === $subject ? '' : $text . "\n" . $subject;
			}
			$out[] = array(
				'subject' => $subject,
				'notify'  => $notify,
			);
			$last  = $kind;
			$text  = $subject;
		}
		return $out;
	}

	/**
	 * The tables of a kind in the option.
	 *
	 * @param string $key `notifier` or `rule`.
	 * @return list<array<mixed>>
	 */
	private static function stored( string $key ): array {
		$stored = get_option( Settings::OPTION, array() );
		$list   = is_array( $stored ) ? $stored[ $key ] ?? array() : array();
		return is_array( $list ) ? array_values( array_filter( $list, 'is_array' ) ) : array();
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
		$labels = array_column( self::webhooks(), 'label' );
		foreach ( array_values( Settings::load()->notifiers ) as $i => $notifier ) {
			$host    = wp_parse_url( (string) $notifier->url, PHP_URL_HOST );
			$where   = $labels[ $i ] . ' (' . ( is_string( $host ) ? $host : '' ) . ')';
			$result  = $sender->send( $notifier, $n );
			$lines[] = array(
				'ok'      => $result->ok,
				/* translators: 1: webhook name and host, 2: the error */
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
		$webhooks = array();
		foreach ( self::posted_rows( 'noroshi_webhooks' ) as $i => $row ) {
			$webhooks[ $i ] = array(
				'label' => is_string( $row['label'] ?? null ) ? sanitize_text_field( $row['label'] ) : '',
				'url'   => is_string( $row['url'] ?? null ) ? sanitize_text_field( $row['url'] ) : '',
			);
		}
		$rules = array();
		foreach ( self::posted_rows( 'noroshi_rules' ) as $row ) {
			$rules[] = array(
				'subject' => is_string( $row['subject'] ?? null ) ? sanitize_textarea_field( $row['subject'] ) : '',
				'notify'  => is_array( $row['notify'] ?? null ) ? array_values( array_map( 'absint', array_filter( $row['notify'], 'is_numeric' ) ) ) : array(),
			);
		}
		$lines = array(
			array(
				'ok'      => true,
				'message' => __( 'Settings saved.', 'noroshi' ),
			),
		);
		foreach ( self::save( $webhooks, $rules ) as $error ) {
			$lines[] = array(
				'ok'      => false,
				'message' => $error,
			);
		}
		self::back( $lines );
	}

	/**
	 * The posted rows of a list, not sanitized yet. The caller has checked the nonce.
	 *
	 * @param string $field The list's field name.
	 * @return array<int|string, array<mixed>>
	 */
	private static function posted_rows( string $field ): array {
		// phpcs:ignore WordPress.Security.NonceVerification.Missing, WordPress.Security.ValidatedSanitizedInput.InputNotSanitized -- checked in handle_save(), which sanitizes each field.
		$posted = isset( $_POST[ $field ] ) ? wp_unslash( $_POST[ $field ] ) : array();
		return is_array( $posted ) ? array_filter( $posted, 'is_array' ) : array();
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
		<style>
			<?php echo esc_html( self::STYLE ); ?>
		</style>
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
				<?php self::render_lists(); ?>
				<?php submit_button( __( 'Save', 'noroshi' ), 'primary', 'submit', false ); ?>
			</form>
			<form method="post" action="<?php echo esc_url( $post ); ?>" style="margin-top: 1em">
				<input type="hidden" name="action" value="noroshi_test">
				<?php wp_nonce_field( 'noroshi_test' ); ?>
				<?php submit_button( __( 'Send test', 'noroshi' ), 'secondary', 'submit', false ); ?>
			</form>
		</div>
		<?php
		wp_print_inline_script_tag( self::SCRIPT );
	}

	/**
	 * The webhooks and the rules, with the templates + copies. Before the first
	 * webhook is saved: one row of each, ready to send all mail to it.
	 *
	 * @return void
	 */
	private static function render_lists(): void {
		$stored   = self::webhooks();
		$rules    = self::rules();
		$names    = array_keys( $stored );
		$webhooks = array_values( $stored );
		if ( array() === $webhooks ) {
			$webhooks = array(
				array(
					'label' => '',
					'url'   => '',
				),
			);
			$names    = array( '' );
			$rules    = array(
				array(
					'subject' => $rules[0]['subject'] ?? '',
					'notify'  => $names,
				),
			) + $rules;
		}
		?>
		<h2><?php esc_html_e( 'Webhooks', 'noroshi' ); ?></h2>
		<p><?php esc_html_e( 'Slack and Discord webhooks are recognised by their URL; any other URL receives JSON.', 'noroshi' ); ?></p>
		<div id="noroshi-webhooks" data-unnamed="<?php esc_attr_e( 'webhook', 'noroshi' ); ?>">
			<?php
			foreach ( $webhooks as $i => $webhook ) {
				self::render_webhook( (string) $i, $webhook['label'], $webhook['url'] );
			}
			?>
		</div>
		<p><?php self::render_icon_button( 'noroshi-webhooks-add', 'noroshi-add', 'plus-alt2', __( 'Add', 'noroshi' ), __( 'Add webhook', 'noroshi' ) ); ?></p>
		<h2><?php esc_html_e( 'Rules', 'noroshi' ); ?></h2>
		<p><?php esc_html_e( 'A rule sends the mail whose subject contains any of its texts (one per line, case-insensitive) to the webhooks ticked in it. Without a text it sends all mail.', 'noroshi' ); ?></p>
		<div id="noroshi-rules">
			<?php
			foreach ( $rules as $i => $rule ) {
				self::render_rule( (string) $i, $rule['subject'], array_column( $webhooks, 'label' ), array_keys( array_intersect( $names, $rule['notify'] ) ) );
			}
			?>
		</div>
		<p><?php self::render_icon_button( 'noroshi-rules-add', 'noroshi-add', 'plus-alt2', __( 'Add', 'noroshi' ), __( 'Add rule', 'noroshi' ) ); ?></p>
		<template id="noroshi-webhooks-new"><?php self::render_webhook( '__index__', '', '' ); ?></template>
		<template id="noroshi-rules-new"><?php self::render_rule( '__index__', '', array(), array() ); ?></template>
		<template id="noroshi-new-choice"><?php self::render_choice( '__index__', '__webhook__', '', false ); ?></template>
		<?php
	}

	/**
	 * The fields of one webhook.
	 *
	 * @param string $index The row's number in the form.
	 * @param string $label Its name.
	 * @param string $url   Its URL.
	 * @return void
	 */
	private static function render_webhook( string $index, string $label, string $url ): void {
		$id   = "noroshi_webhook_$index";
		$name = "noroshi_webhooks[$index]";
		?>
		<div class="noroshi-row" data-index="<?php echo esc_attr( $index ); ?>">
			<div class="noroshi-field">
				<label for="<?php echo esc_attr( $id ); ?>_label"><?php esc_html_e( 'Name', 'noroshi' ); ?></label>
				<input type="text" id="<?php echo esc_attr( $id ); ?>_label" name="<?php echo esc_attr( $name ); ?>[label]" value="<?php echo esc_attr( $label ); ?>" placeholder="ops-slack">
			</div>
			<div class="noroshi-field noroshi-wide">
				<label for="<?php echo esc_attr( $id ); ?>_url"><?php esc_html_e( 'Webhook URL', 'noroshi' ); ?></label>
				<input type="text" id="<?php echo esc_attr( $id ); ?>_url" name="<?php echo esc_attr( $name ); ?>[url]" value="<?php echo esc_attr( $url ); ?>" class="code" placeholder="https://hooks.slack.com/services/…">
			</div>
			<?php self::render_icon_button( $id . '_remove', 'noroshi-remove', 'minus', __( 'Remove', 'noroshi' ), trim( __( 'Remove webhook', 'noroshi' ) . ' ' . $label ) ); ?>
		</div>
		<?php
	}

	/**
	 * The fields of one rule.
	 *
	 * @param string   $index   The row's number in the form.
	 * @param string   $subject What the subject must contain, one per line.
	 * @param string[] $labels  The webhooks' names.
	 * @param int[]    $chosen  The numbers of the webhooks it sends to.
	 * @return void
	 */
	private static function render_rule( string $index, string $subject, array $labels, array $chosen ): void {
		$id = "noroshi_rule_$index";
		?>
		<div class="noroshi-row" data-index="<?php echo esc_attr( $index ); ?>">
			<fieldset class="noroshi-field">
				<legend><?php esc_html_e( 'Send to', 'noroshi' ); ?></legend>
				<div class="noroshi-choices">
					<?php
					foreach ( $labels as $i => $label ) {
						self::render_choice( $index, (string) $i, $label, in_array( $i, $chosen, true ) );
					}
					?>
				</div>
			</fieldset>
			<div class="noroshi-field noroshi-wide">
				<label for="<?php echo esc_attr( $id ); ?>_subject"><?php esc_html_e( 'Subject contains', 'noroshi' ); ?></label>
				<textarea id="<?php echo esc_attr( $id ); ?>_subject" name="noroshi_rules[<?php echo esc_attr( $index ); ?>][subject]" rows="3" placeholder="<?php esc_attr_e( 'All mail', 'noroshi' ); ?>"><?php echo esc_textarea( $subject ); ?></textarea>
			</div>
			<?php self::render_icon_button( $id . '_remove', 'noroshi-remove', 'minus', __( 'Remove', 'noroshi' ), trim( __( 'Remove rule', 'noroshi' ) . ' ' . str_replace( "\n", ', ', $subject ) ) ); ?>
		</div>
		<?php
	}

	/**
	 * A webhook to tick in a rule.
	 *
	 * @param string $rule    The rule's number in the form.
	 * @param string $webhook The webhook's.
	 * @param string $label   The webhook's name.
	 * @param bool   $chosen  Whether the rule sends to it.
	 * @return void
	 */
	private static function render_choice( string $rule, string $webhook, string $label, bool $chosen ): void {
		?>
		<label class="noroshi-choice" data-webhook="<?php echo esc_attr( $webhook ); ?>"><input type="checkbox" name="noroshi_rules[<?php echo esc_attr( $rule ); ?>][notify][]" value="<?php echo esc_attr( $webhook ); ?>"<?php checked( $chosen ); ?>> <span><?php echo esc_html( $label ); ?></span></label>
		<?php
	}

	/**
	 * A button with an icon only; what it does shows on hover and on keyboard focus.
	 *
	 * @param string $id        Its id.
	 * @param string $css_class Its class.
	 * @param string $icon      The dashicon.
	 * @param string $tip       What it does.
	 * @param string $label     The same with what it does it to, for screen readers.
	 * @return void
	 */
	private static function render_icon_button( string $id, string $css_class, string $icon, string $tip, string $label ): void {
		?>
		<button type="button" id="<?php echo esc_attr( $id ); ?>" class="button noroshi-icon <?php echo esc_attr( $css_class ); ?>" aria-label="<?php echo esc_attr( $label ); ?>" data-tip="<?php echo esc_attr( $tip ); ?>"><span class="dashicons dashicons-<?php echo esc_attr( $icon ); ?>" aria-hidden="true"></span></button>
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
}
