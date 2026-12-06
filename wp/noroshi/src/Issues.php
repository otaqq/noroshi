<?php
/**
 * Problems found while reading a configuration.
 *
 * @package Noroshi
 */

namespace Noroshi;

/**
 * Collects every problem, so that all of them can be shown at once. The
 * messages are plain text and contain configured names: escape them when
 * printing.
 */
final class Issues {

	/**
	 * The messages, in the order found.
	 *
	 * @var list<string>
	 */
	private $messages = array();

	/**
	 * Records a problem.
	 *
	 * @param string $message What is wrong, starting with where.
	 * @return void
	 */
	public function add( string $message ): void {
		$this->messages[] = $message;
	}

	/**
	 * Every recorded problem.
	 *
	 * @return list<string>
	 */
	public function all(): array {
		return $this->messages;
	}

	/**
	 * Whether nothing was recorded.
	 *
	 * @return bool
	 */
	public function is_empty(): bool {
		return array() === $this->messages;
	}
}
