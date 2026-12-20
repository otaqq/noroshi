<?php
/**
 * Request bodies per notifier type (docs/notifiers.md). Pure: sends nothing.
 *
 * @package Noroshi
 */

namespace Noroshi;

/**
 * Builds the JSON body (as an array) each notifier type is sent. Texts are
 * cut to the vendors' limits first, because Slack and Discord reject an
 * over-long message instead of truncating it.
 */
final class Payload {

	/**
	 * The notifier types the plugin has.
	 */
	public const TYPES = array( 'slack', 'discord', 'webhook' );

	private const NO_SUBJECT = '(no subject)';

	/**
	 * The request body for `$type`.
	 *
	 * @param string       $type One of self::TYPES.
	 * @param Notification $n    The notification.
	 * @return array<string, mixed>
	 */
	public static function body( string $type, Notification $n ): array {
		switch ( $type ) {
			case 'slack':
				return self::slack( $n );
			case 'discord':
				return self::discord( $n );
			default:
				return self::webhook( $n );
		}
	}

	/**
	 * The subject, or a placeholder for an empty one.
	 *
	 * @param Notification $n The notification.
	 * @return string
	 */
	private static function title( Notification $n ): string {
		return Text::is_blank( $n->title ) ? self::NO_SUBJECT : $n->title;
	}

	/**
	 * `[label, value]` pairs shown under the title; empty values are left out.
	 *
	 * @param Notification $n The notification.
	 * @return list<array{string, string}>
	 */
	private static function meta( Notification $n ): array {
		$out = array();
		if ( '' !== $n->from ) {
			$out[] = array( 'From', $n->from );
		}
		if ( array() !== $n->to ) {
			$out[] = array( 'To', implode( ', ', $n->to ) );
		}
		if ( null !== $n->date ) {
			$out[] = array( 'Date', $n->date );
		}
		if ( '' !== $n->rule ) {
			$out[] = array( 'Rule', $n->rule );
		}
		if ( null !== $n->mailbox ) {
			$out[] = array( 'Mailbox', $n->mailbox );
		}
		return $out;
	}

	/**
	 * Slack Block Kit: header, rich_text (body), context (meta).
	 *
	 * @param Notification $n The notification.
	 * @return array<string, mixed>
	 */
	private static function slack( Notification $n ): array {
		$plain  = static function ( string $text ): array {
			return array(
				'type'  => 'plain_text',
				'text'  => $text,
				'emoji' => false,
			);
		};
		$blocks = array(
			array(
				'type' => 'header',
				'text' => $plain( Text::truncate( self::title( $n ), 150 ) ),
			),
		);
		if ( ! Text::is_blank( $n->body ) ) {
			// rich_text, not a section's plain_text: Slack's clients fold the line breaks of plain_text. Its `text`
			// element is shown as typed too, without markup or mentions.
			$blocks[] = array(
				'type'     => 'rich_text',
				'elements' => array(
					array(
						'type'     => 'rich_text_section',
						'elements' => array(
							array(
								'type' => 'text',
								'text' => Text::truncate( Text::trim_end( $n->body ), 3000 ),
							),
						),
					),
				),
			);
		}
		$meta = array_map(
			static function ( array $pair ): string {
				return $pair[0] . ': ' . $pair[1];
			},
			self::meta( $n )
		);
		if ( array() !== $meta ) {
			$blocks[] = array(
				'type'     => 'context',
				'elements' => array( $plain( Text::truncate( implode( '  |  ', $meta ), 2000 ) ) ),
			);
		}
		// `text` is the fallback for notifications; Slack parses it as mrkdwn, so escape it.
		return array(
			'text'   => str_replace( array( '&', '<', '>' ), array( '&amp;', '&lt;', '&gt;' ), Text::truncate( self::title( $n ), 3000 ) ),
			'blocks' => $blocks,
		);
	}

	/**
	 * Discord: one embed, mentions disabled, under the 6000 total.
	 *
	 * @param Notification $n The notification.
	 * @return array<string, mixed>
	 */
	private static function discord( Notification $n ): array {
		$title  = Text::truncate( self::title( $n ), 256 );
		$fields = array();
		$used   = Text::utf16_len( $title );
		foreach ( self::meta( $n ) as list( $name, $value ) ) {
			if ( 'Date' === $name ) {
				continue;
			}
			$value    = Text::truncate( $value, 1024 );
			$used    += Text::utf16_len( $name ) + Text::utf16_len( $value );
			$fields[] = array(
				'name'   => $name,
				'value'  => $value,
				'inline' => false,
			);
		}
		$description = Text::truncate( Text::trim_end( $n->body ), min( 4096, max( 0, 6000 - $used ) ) );

		$embed = array(
			'title'  => $title,
			'fields' => $fields,
		);
		if ( ! Text::is_blank( $description ) ) {
			$embed['description'] = $description;
		}
		if ( null !== $n->date ) {
			$embed['timestamp'] = $n->date;
		}
		// Never ping anyone because a mail happened to contain @everyone or <@id>.
		return array(
			'allowed_mentions' => array( 'parse' => array() ),
			'embeds'           => array( $embed ),
		);
	}

	/**
	 * The generic payload, untruncated.
	 *
	 * @param Notification $n The notification.
	 * @return array<string, mixed>
	 */
	private static function webhook( Notification $n ): array {
		$body = array(
			'source' => 'noroshi',
			'rule'   => $n->rule,
			'title'  => $n->title,
			'body'   => $n->body,
			'from'   => $n->from,
			'to'     => $n->to,
		);
		if ( null !== $n->mailbox ) {
			$body['mailbox'] = $n->mailbox;
		}
		if ( null !== $n->date ) {
			$body['date'] = $n->date;
		}
		return $body;
	}
}
