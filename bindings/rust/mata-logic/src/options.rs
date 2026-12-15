//! Options of a query.

use std::time::Duration;

/// The options of a query that every front end passes on to the
/// [engine](mata_lazy::Options). Each tape reads bits, and a front end picks
/// the alphabets, the order of the search and the plan itself.
///
/// ```
/// use std::time::Duration;
///
/// use mata_logic::Options;
///
/// let options = Options::new()
///     .max_states(100_000)
///     .time_limit(Duration::from_secs(10));
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
	lazy: mata_lazy::Options,
	length_limited: bool,
}

impl Options {
	/// No limits, with subsumption.
	#[must_use]
	pub fn new() -> Options {
		Options::default()
	}

	/// Stops a query that holds more than `max_states` macrostates, as
	/// [`max_states`](mata_lazy::Options::max_states) of the engine.
	#[must_use]
	pub fn max_states(mut self, max_states: usize) -> Options {
		self.lazy = self.lazy.max_states(max_states);
		self
	}

	/// Stops a query that runs longer than `limit`, as
	/// [`time_limit`](mata_lazy::Options::time_limit) of the engine.
	#[must_use]
	pub fn time_limit(mut self, limit: Duration) -> Options {
		self.lazy = self.lazy.time_limit(limit);
		self
	}

	/// Keeps the successors that a query caches within `bytes`, as
	/// [`cache_budget`](mata_lazy::Options::cache_budget) of the engine.
	#[must_use]
	pub fn cache_budget(mut self, bytes: usize) -> Options {
		self.lazy = self.lazy.cache_budget(bytes);
		self
	}

	/// Searches only words of at most `steps` letters, padding included, as
	/// [`max_length`](mata_lazy::Options::max_length) of the engine.
	#[must_use]
	pub fn max_length(mut self, steps: usize) -> Options {
		self.lazy = self.lazy.max_length(steps);
		self.length_limited = true;

		self
	}

	/// Searches for a model with the fewest bits (off by default), as
	/// [`shortest`](mata_lazy::Options::shortest) of the engine. LIA queries
	/// always do.
	#[must_use]
	pub fn shortest(mut self, enabled: bool) -> Options {
		self.lazy = self.lazy.shortest(enabled);
		self
	}

	/// Prunes with simulation-based subsumption (on by default), as
	/// [`subsumption`](mata_lazy::Options::subsumption) of the engine. Off, a
	/// query is a plain reachability check, which helps to cross-check answers.
	#[must_use]
	pub fn subsumption(mut self, enabled: bool) -> Options {
		self.lazy = self.lazy.subsumption(enabled);
		self
	}

	/// The engine options.
	pub(crate) fn lazy(&self) -> &mata_lazy::Options {
		&self.lazy
	}

	/// Whether a query searches only words up to a length.
	pub(crate) fn is_length_limited(&self) -> bool {
		self.length_limited
	}
}
