/// `std::mt19937_64` and libstdc++'s paired-draw Fisher–Yates shuffle.
pub(super) struct Shuffle {
	state: [u64; 312],
	next: usize,
}

impl Shuffle {
	pub(super) fn new(seed: u64) -> Self {
		let mut state = [seed; 312];
		for i in 1..state.len() {
			let x = state[i - 1];
			state[i] = 6_364_136_223_846_793_005u64
				.wrapping_mul(x ^ (x >> 62))
				.wrapping_add(i as u64);
		}
		Self { state, next: 312 }
	}

	fn next(&mut self) -> u64 {
		if self.next == 312 {
			let mask = (1 << 31) - 1;
			for i in 0..312 {
				let x = (self.state[i] & !mask) | (self.state[(i + 1) % 312] & mask);
				let odd = if x & 1 == 0 { 0 } else { 0xb502_6f5a_a966_19e9 };
				self.state[i] = self.state[(i + 156) % 312] ^ (x >> 1) ^ odd;
			}
			self.next = 0;
		}
		let mut x = self.state[self.next];
		self.next += 1;
		x ^= (x >> 29) & 0x5555_5555_5555_5555;
		x ^= (x << 17) & 0x71d6_7fff_eda6_0000;
		x ^= (x << 37) & 0xfff7_eee0_0000_0000;
		x ^ (x >> 43)
	}

	fn uniform(&mut self, bound: u64) -> usize {
		let threshold = bound.wrapping_neg() % bound;
		loop {
			let product = u128::from(self.next()) * u128::from(bound);
			if product as u64 >= threshold {
				return (product >> 64) as usize;
			}
		}
	}

	pub(super) fn shuffle<T>(&mut self, values: &mut [T]) {
		let len = values.len();
		if len < 2 {
			return;
		}
		if len <= u64::MAX as usize / len {
			let mut i = 1;
			if len.is_multiple_of(2) {
				values.swap(i, self.uniform(2));
				i += 1;
			}
			while i < len {
				let range = i + 2;
				let combined = self.uniform(((i + 1) * range) as u64);
				values.swap(i, combined / range);
				values.swap(i + 1, combined % range);
				i += 2;
			}
		} else {
			for i in 1..len {
				values.swap(i, self.uniform(i as u64 + 1));
			}
		}
	}
}
