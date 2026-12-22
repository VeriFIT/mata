//! libstdc++'s `std::unordered_map<StateSet, State>` with mata's `std::hash<OrdVector>`, as libmata (built with
//! GCC 16) uses it in its residual reductions: the same buckets, prime rehash policy and singly linked node list,
//! so that iteration visits the entries in libmata's order. The keys own their memory; a hash is computed once
//! by the caller and cached in the node.

use crate::State;

/// No node.
const NIL: u32 = u32::MAX;
/// The node before the first one (`_M_before_begin`).
const BEFORE_BEGIN: u32 = 0;

/// `_Prime_rehash_policy::_M_next_bkt`'s table for bucket counts below 14.
const FAST_BUCKETS: [usize; 14] = [2, 2, 2, 3, 5, 5, 7, 7, 11, 11, 11, 11, 13, 13];

/// libstdc++'s 64-bit `__prime_list` from its seventh entry (17) on, read from the GCC 16.2 runtime by calling
/// `_Prime_rehash_policy::_M_next_bkt`; the last one is returned for anything above the one before it.
const PRIMES: [u64; 298] = [
	17,
	19,
	23,
	29,
	31,
	37,
	41,
	43,
	47,
	53,
	59,
	61,
	67,
	71,
	73,
	79,
	83,
	89,
	97,
	103,
	109,
	113,
	127,
	137,
	139,
	149,
	157,
	167,
	179,
	193,
	199,
	211,
	227,
	241,
	257,
	277,
	293,
	313,
	337,
	359,
	383,
	409,
	439,
	467,
	503,
	541,
	577,
	619,
	661,
	709,
	761,
	823,
	887,
	953,
	1031,
	1109,
	1193,
	1289,
	1381,
	1493,
	1613,
	1741,
	1879,
	2029,
	2179,
	2357,
	2549,
	2753,
	2971,
	3209,
	3469,
	3739,
	4027,
	4349,
	4703,
	5087,
	5503,
	5953,
	6427,
	6949,
	7517,
	8123,
	8783,
	9497,
	10273,
	11113,
	12011,
	12983,
	14033,
	15173,
	16411,
	17749,
	19183,
	20753,
	22447,
	24281,
	26267,
	28411,
	30727,
	33223,
	35933,
	38873,
	42043,
	45481,
	49201,
	53201,
	57557,
	62233,
	67307,
	72817,
	78779,
	85229,
	92203,
	99733,
	107_897,
	116_731,
	126_271,
	136_607,
	147_793,
	159_871,
	172_933,
	187_091,
	202_409,
	218_971,
	236_897,
	256_279,
	277_261,
	299_951,
	324_503,
	351_061,
	379_787,
	410_857,
	444_487,
	480_881,
	520_241,
	562_841,
	608_903,
	658_753,
	712_697,
	771_049,
	834_181,
	902_483,
	976_369,
	1_056_323,
	1_142_821,
	1_236_397,
	1_337_629,
	1_447_153,
	1_565_659,
	1_693_859,
	1_832_561,
	1_982_627,
	2_144_977,
	2_320_627,
	2_510_653,
	2_716_249,
	2_938_679,
	3_179_303,
	3_439_651,
	3_721_303,
	4_026_031,
	4_355_707,
	4_712_381,
	5_098_259,
	5_515_729,
	5_967_347,
	6_456_007,
	6_984_629,
	7_556_579,
	8_175_383,
	8_844_859,
	9_569_143,
	10_352_717,
	11_200_489,
	12_117_689,
	13_109_983,
	14_183_539,
	15_345_007,
	16_601_593,
	17_961_079,
	19_431_899,
	21_023_161,
	22_744_717,
	24_607_243,
	26_622_317,
	28_802_401,
	31_160_981,
	33_712_729,
	36_473_443,
	39_460_231,
	42_691_603,
	46_187_573,
	49_969_847,
	54_061_849,
	58_488_943,
	63_278_561,
	68_460_391,
	74_066_549,
	80_131_819,
	86_693_767,
	93_793_069,
	101_473_717,
	109_783_337,
	118_773_397,
	128_499_677,
	139_022_417,
	150_406_843,
	162_723_577,
	176_048_909,
	190_465_427,
	206_062_531,
	222_936_881,
	241_193_053,
	260_944_219,
	282_312_799,
	305_431_229,
	330_442_829,
	357_502_601,
	386_778_277,
	418_451_333,
	452_718_089,
	489_790_921,
	529_899_637,
	573_292_817,
	620_239_453,
	671_030_513,
	725_980_837,
	785_430_967,
	849_749_479,
	919_334_987,
	994_618_837,
	1_076_067_617,
	1_164_186_217,
	1_259_520_799,
	1_362_662_261,
	1_474_249_943,
	1_594_975_441,
	1_725_587_117,
	1_866_894_511,
	2_019_773_507,
	2_185_171_673,
	2_364_114_217,
	2_557_710_269,
	2_767_159_799,
	2_993_761_039,
	3_238_918_481,
	3_504_151_727,
	3_791_104_843,
	4_101_556_399,
	4_294_967_291,
	6_442_450_933,
	8_589_934_583,
	12_884_901_857,
	17_179_869_143,
	25_769_803_693,
	34_359_738_337,
	51_539_607_367,
	68_719_476_731,
	103_079_215_087,
	137_438_953_447,
	206_158_430_123,
	274_877_906_899,
	412_316_860_387,
	549_755_813_881,
	824_633_720_731,
	1_099_511_627_689,
	1_649_267_441_579,
	2_199_023_255_531,
	3_298_534_883_309,
	4_398_046_511_093,
	6_597_069_766_607,
	8_796_093_022_151,
	13_194_139_533_241,
	17_592_186_044_399,
	26_388_279_066_581,
	35_184_372_088_777,
	52_776_558_133_177,
	70_368_744_177_643,
	105_553_116_266_399,
	140_737_488_355_213,
	211_106_232_532_861,
	281_474_976_710_597,
	562_949_953_421_231,
	1_125_899_906_842_597,
	2_251_799_813_685_119,
	4_503_599_627_370_449,
	9_007_199_254_740_881,
	18_014_398_509_481_951,
	36_028_797_018_963_913,
	72_057_594_037_927_931,
	144_115_188_075_855_859,
	288_230_376_151_711_717,
	576_460_752_303_423_433,
	1_152_921_504_606_846_883,
	2_305_843_009_213_693_951,
	4_611_686_018_427_387_847,
	9_223_372_036_854_775_783,
	18_446_744_073_709_551_557,
];

#[derive(Debug)]
struct Node {
	key: Vec<State>,
	hash: u64,
	value: State,
	next: u32,
}

/// An `std::unordered_map<StateSet, State>` iterating in libstdc++'s order. Nodes are never freed: an extracted
/// node only leaves the list.
#[derive(Debug)]
pub(super) struct StdSubsetMap {
	/// `nodes[0]` is the before-begin node.
	nodes: Vec<Node>,
	/// The node before the first node of each bucket, or [`NIL`].
	buckets: Vec<u32>,
	len: usize,
	/// `_Prime_rehash_policy::_M_next_resize`.
	next_resize: usize,
}

impl StdSubsetMap {
	/// The empty map: one bucket and no allocation, as a default-constructed `unordered_map`.
	pub(super) fn new() -> Self {
		StdSubsetMap {
			nodes: vec![Node {
				key: Vec::new(),
				hash: 0,
				value: 0,
				next: NIL,
			}],
			buckets: vec![NIL],
			len: 0,
			next_resize: 0,
		}
	}

	#[inline]
	fn bucket_of(&self, hash: u64) -> usize {
		(hash % self.buckets.len() as u64) as usize
	}

	/// The node of `key` of hash `hash`.
	#[inline]
	pub(super) fn find(&self, key: &[State], hash: u64) -> Option<u32> {
		if self.len == 0 {
			return None;
		}
		let bucket = self.bucket_of(hash);
		let before = self.buckets[bucket];
		if before == NIL {
			return None;
		}
		let mut node = self.nodes[before as usize].next;
		loop {
			let current = &self.nodes[node as usize];
			if current.hash == hash && current.key == key {
				return Some(node);
			}
			node = current.next;
			if node == NIL || self.bucket_of(self.nodes[node as usize].hash) != bucket {
				return None;
			}
		}
	}

	/// Whether `key` of hash `hash` is present.
	#[inline]
	pub(super) fn contains(&self, key: &[State], hash: u64) -> bool {
		self.find(key, hash).is_some()
	}

	/// The key of `node`.
	#[inline]
	pub(super) fn key(&self, node: u32) -> &[State] {
		&self.nodes[node as usize].key
	}

	/// The value of `node`.
	#[inline]
	pub(super) fn value(&self, node: u32) -> State {
		self.nodes[node as usize].value
	}

	/// The first node in iteration order, or `None`.
	#[inline]
	pub(super) fn first(&self) -> Option<u32> {
		self.after(BEFORE_BEGIN)
	}

	/// The node after `node` in iteration order, or `None`.
	#[inline]
	pub(super) fn after(&self, node: u32) -> Option<u32> {
		let next = self.nodes[node as usize].next;
		(next != NIL).then_some(next)
	}

	/// Inserts `key`, which must be absent, with its hash `hash` and value `value` (`_M_insert_unique_node`).
	pub(super) fn insert_new(&mut self, key: Vec<State>, hash: u64, value: State) {
		if let Some(bucket_count) = self.need_rehash(self.buckets.len(), self.len, 1) {
			self.rehash_to(bucket_count);
		}
		let node = to_index(self.nodes.len());
		self.nodes.push(Node {
			key,
			hash,
			value,
			next: NIL,
		});
		self.insert_bucket_begin(self.bucket_of(hash), node);
		self.len += 1;
	}

	/// Removes `node` from the map and returns its key, hash and value (`extract(const_iterator)`).
	pub(super) fn extract(&mut self, node: u32) -> (Vec<State>, u64, State) {
		let bucket = self.bucket_of(self.nodes[node as usize].hash);
		let mut prev = self.buckets[bucket];
		while self.nodes[prev as usize].next != node {
			prev = self.nodes[prev as usize].next;
		}
		let next = self.nodes[node as usize].next;
		if prev == self.buckets[bucket] {
			// _M_remove_bucket_begin
			if next == NIL {
				self.buckets[bucket] = NIL;
			} else {
				let next_bucket = self.bucket_of(self.nodes[next as usize].hash);
				if next_bucket != bucket {
					self.buckets[next_bucket] = self.buckets[bucket];
					self.buckets[bucket] = NIL;
				}
			}
		} else if next != NIL {
			let next_bucket = self.bucket_of(self.nodes[next as usize].hash);
			if next_bucket != bucket {
				self.buckets[next_bucket] = prev;
			}
		}
		self.nodes[prev as usize].next = next;
		self.len -= 1;
		let extracted = &mut self.nodes[node as usize];
		extracted.next = NIL;
		(
			std::mem::take(&mut extracted.key),
			extracted.hash,
			extracted.value,
		)
	}

	/// Makes room for `n` entries (`reserve(n)`, that is `rehash(n)` at the load factor 1).
	pub(super) fn reserve(&mut self, n: usize) {
		let saved = self.next_resize;
		let bucket_count = self.next_bucket((self.len + 1).max(n));
		if bucket_count == self.buckets.len() {
			self.next_resize = saved;
		} else {
			self.rehash_to(bucket_count);
		}
	}

	/// `_M_insert_bucket_begin`.
	fn insert_bucket_begin(&mut self, bucket: usize, node: u32) {
		let before = self.buckets[bucket];
		if before == NIL {
			let first = self.nodes[BEFORE_BEGIN as usize].next;
			self.nodes[node as usize].next = first;
			self.nodes[BEFORE_BEGIN as usize].next = node;
			if first != NIL {
				let first_bucket = self.bucket_of(self.nodes[first as usize].hash);
				self.buckets[first_bucket] = node;
			}
			self.buckets[bucket] = BEFORE_BEGIN;
		} else {
			self.nodes[node as usize].next = self.nodes[before as usize].next;
			self.nodes[before as usize].next = node;
		}
	}

	/// `_M_rehash` for unique keys.
	fn rehash_to(&mut self, bucket_count: usize) {
		let mut buckets = vec![NIL; bucket_count];
		let mut node = self.nodes[BEFORE_BEGIN as usize].next;
		self.nodes[BEFORE_BEGIN as usize].next = NIL;
		let mut begin_bucket = 0;
		while node != NIL {
			let next = self.nodes[node as usize].next;
			let bucket = (self.nodes[node as usize].hash % bucket_count as u64) as usize;
			if buckets[bucket] == NIL {
				let first = self.nodes[BEFORE_BEGIN as usize].next;
				self.nodes[node as usize].next = first;
				self.nodes[BEFORE_BEGIN as usize].next = node;
				buckets[bucket] = BEFORE_BEGIN;
				if first != NIL {
					buckets[begin_bucket] = node;
				}
				begin_bucket = bucket;
			} else {
				let before = buckets[bucket];
				self.nodes[node as usize].next = self.nodes[before as usize].next;
				self.nodes[before as usize].next = node;
			}
			node = next;
		}
		self.buckets = buckets;
	}

	/// `_Prime_rehash_policy::_M_next_bkt` at the load factor 1, where `floor(count * 1.0)` is `count` below
	/// 2^53.
	fn next_bucket(&mut self, n: usize) -> usize {
		if n < FAST_BUCKETS.len() {
			if n == 0 {
				return 1;
			}
			self.next_resize = FAST_BUCKETS[n];
			return FAST_BUCKETS[n];
		}
		let last = PRIMES.len() - 1;
		let index = PRIMES[..last].partition_point(|&prime| prime < n as u64);
		let prime = PRIMES[index] as usize;
		self.next_resize = if index == last { usize::MAX } else { prime };
		prime
	}

	/// `_Prime_rehash_policy::_M_need_rehash` at the load factor 1: the new bucket count, if any.
	fn need_rehash(&mut self, bucket_count: usize, len: usize, inserted: usize) -> Option<usize> {
		if len + inserted <= self.next_resize {
			return None;
		}
		// Nothing allocated yet (`_M_next_resize` 0): at least 11 buckets.
		let min_buckets = (len + inserted).max(if self.next_resize == 0 { 11 } else { 0 });
		if min_buckets >= bucket_count {
			return Some(self.next_bucket((min_buckets + 1).max(bucket_count * 2)));
		}
		self.next_resize = bucket_count;
		None
	}
}

fn to_index(index: usize) -> u32 {
	u32::try_from(index).expect("fewer than 2^32 map nodes")
}
