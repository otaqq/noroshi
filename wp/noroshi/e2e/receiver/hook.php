<?php
/**
 * E2E webhook receiver: appends each request body as one line to a file in
 * the container's temporary directory. Mapped into the wp-env tests site only.
 *
 * @package Noroshi
 */

// phpcs:disable WordPress.WP.AlternativeFunctions -- runs outside WordPress
file_put_contents( sys_get_temp_dir() . '/noroshi-e2e.jsonl', str_replace( "\n", ' ', (string) file_get_contents( 'php://input' ) ) . "\n", FILE_APPEND | LOCK_EX );
http_response_code( 200 );
