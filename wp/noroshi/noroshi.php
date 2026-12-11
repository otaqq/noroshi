<?php
/**
 * Plugin Name:       noroshi
 * Plugin URI:        https://github.com/otaqq/noroshi
 * Description:       Forwards alert emails sent by WordPress (security plugins, backups, updates) to Slack, Discord or a webhook.
 * Version:           0.1.1
 * Requires at least: 6.4
 * Requires PHP:      7.4
 * Author:            otaqq
 * License:           GPL-2.0-or-later
 * License URI:       https://www.gnu.org/licenses/gpl-2.0.html
 * Text Domain:       noroshi
 * Domain Path:       /languages
 *
 * @package Noroshi
 */

defined( 'ABSPATH' ) || exit;

require_once __DIR__ . '/src/autoload.php';

Noroshi\Plugin::boot();
