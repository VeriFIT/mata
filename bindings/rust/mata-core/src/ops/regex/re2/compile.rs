//! RE2's compiler (`re2/compile.cc`) and the program passes Mata's conversion depends on (`re2/prog.cc`:
//! `Optimize` and `Flatten`). Reversed programs, byte maps and prefix acceleration do not change the
//! instructions and are not ported.

use std::collections::HashMap;

use super::parse::encode_rune;
use super::regexp::flags::{FOLD_CASE, LATIN1, NON_GREEDY};
use super::regexp::{Arena, Id, Op, Walker, walk};
use super::simplify::simplify;
use super::{RUNE_MAX, Rune};

/// `sizeof(re2::Prog)` and `sizeof(re2::Prog::Inst)` of the vendored RE2 on 64-bit targets, which turn a memory
/// budget into an instruction limit.
const SIZEOF_PROG: i64 = 408;
const SIZEOF_INST: i64 = 8;
const MAX_INST: i64 = (1 << 28) - 1;

fn byte(rune: Rune) -> u8 {
	u8::try_from(rune).expect("a byte-valued rune")
}

/// RE2's `InstOp`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum InstOp {
	#[default]
	Alt,
	AltMatch,
	ByteRange,
	Capture,
	EmptyWidth,
	Match,
	Nop,
	Fail,
}

/// One instruction (`Prog::Inst`). A zeroed RE2 instruction is an `Alt` to 0.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Inst {
	pub(super) op: InstOp,
	pub(super) out: u32,
	pub(super) out1: u32,
	pub(super) lo: u8,
	pub(super) hi: u8,
	pub(super) foldcase: bool,
	/// Whether the instruction ends its list in a flattened program.
	pub(super) last: bool,
}

impl Inst {
	fn byte_range(lo: Rune, hi: Rune, foldcase: bool, out: u32) -> Self {
		Inst {
			op: InstOp::ByteRange,
			out,
			lo: byte(lo & 0xFF),
			hi: byte(hi & 0xFF),
			foldcase,
			..Inst::default()
		}
	}
}

#[derive(Clone, Copy, Debug, Default)]
struct PatchList {
	head: u32,
	tail: u32,
}

impl PatchList {
	fn mk(p: u32) -> Self {
		PatchList { head: p, tail: p }
	}
}

/// A compiled fragment: its entry, the outs left to patch, and whether it matches the empty string.
#[derive(Clone, Copy, Debug, Default)]
struct Frag {
	begin: u32,
	end: PatchList,
	nullable: bool,
}

fn is_no_match(frag: Frag) -> bool {
	frag.begin == 0
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Encoding {
	Utf8,
	Latin1,
}

struct Compiler<'a> {
	arena: &'a Arena,
	inst: Vec<Inst>,
	max_ninst: i64,
	failed: bool,
	encoding: Encoding,
	rune_cache: HashMap<u64, u32>,
	rune_range: Frag,
}

impl Compiler<'_> {
	fn patch(&mut self, mut list: PatchList, p: u32) {
		while list.head != 0 {
			let inst = &mut self.inst[(list.head >> 1) as usize];
			if list.head & 1 != 0 {
				list.head = inst.out1;
				inst.out1 = p;
			} else {
				list.head = inst.out;
				inst.out = p;
			}
		}
	}

	fn append(&mut self, l1: PatchList, l2: PatchList) -> PatchList {
		if l1.head == 0 {
			return l2;
		}
		if l2.head == 0 {
			return l1;
		}
		let inst = &mut self.inst[(l1.tail >> 1) as usize];
		if l1.tail & 1 != 0 {
			inst.out1 = l2.head;
		} else {
			inst.out = l2.head;
		}
		PatchList {
			head: l1.head,
			tail: l2.tail,
		}
	}

	fn alloc_inst(&mut self, n: usize) -> Option<u32> {
		let used = i64::try_from(self.inst.len()).expect("an instruction count fits in i64");
		let added = i64::try_from(n).expect("an instruction count fits in i64");
		if self.failed || used + added > self.max_ninst {
			self.failed = true;
			return None;
		}
		let id = self.inst.len() as u32;
		self.inst.resize(self.inst.len() + n, Inst::default());
		Some(id)
	}

	fn alloc(&mut self, inst: Inst) -> Option<u32> {
		let id = self.alloc_inst(1)?;
		self.inst[id as usize] = inst;
		Some(id)
	}

	fn cat(&mut self, a: Frag, b: Frag) -> Frag {
		if is_no_match(a) || is_no_match(b) {
			return Frag::default();
		}
		let begin = self.inst[a.begin as usize];
		if begin.op == InstOp::Nop && a.end.head == a.begin << 1 && begin.out == 0 {
			self.patch(a.end, b.begin);
			return b;
		}
		self.patch(a.end, b.begin);
		Frag {
			begin: a.begin,
			end: b.end,
			nullable: a.nullable && b.nullable,
		}
	}

	fn alt(&mut self, a: Frag, b: Frag) -> Frag {
		if is_no_match(a) {
			return b;
		}
		if is_no_match(b) {
			return a;
		}
		let Some(id) = self.alloc(Inst {
			op: InstOp::Alt,
			out: a.begin,
			out1: b.begin,
			..Inst::default()
		}) else {
			return Frag::default();
		};
		Frag {
			begin: id,
			end: self.append(a.end, b.end),
			nullable: a.nullable || b.nullable,
		}
	}

	/// The loop instruction of `*`, `+` and `?`: an `Alt` preferring `a` unless `nongreedy`, and its open out.
	fn loop_alt(&mut self, a: Frag, nongreedy: bool) -> Option<(u32, PatchList)> {
		let (out, out1) = if nongreedy {
			(0, a.begin)
		} else {
			(a.begin, 0)
		};
		let id = self.alloc(Inst {
			op: InstOp::Alt,
			out,
			out1,
			..Inst::default()
		})?;
		let open = if nongreedy { id << 1 } else { (id << 1) | 1 };
		Some((id, PatchList::mk(open)))
	}

	fn plus(&mut self, a: Frag, nongreedy: bool) -> Frag {
		let Some((id, list)) = self.loop_alt(a, nongreedy) else {
			return Frag::default();
		};
		self.patch(a.end, id);
		Frag {
			begin: a.begin,
			end: list,
			nullable: a.nullable,
		}
	}

	fn star(&mut self, a: Frag, nongreedy: bool) -> Frag {
		if a.nullable {
			let plus = self.plus(a, nongreedy);
			return self.quest(plus, nongreedy);
		}
		let Some((id, list)) = self.loop_alt(a, nongreedy) else {
			return Frag::default();
		};
		self.patch(a.end, id);
		Frag {
			begin: id,
			end: list,
			nullable: true,
		}
	}

	fn quest(&mut self, a: Frag, nongreedy: bool) -> Frag {
		if is_no_match(a) {
			return self.nop();
		}
		let Some((id, list)) = self.loop_alt(a, nongreedy) else {
			return Frag::default();
		};
		Frag {
			begin: id,
			end: self.append(list, a.end),
			nullable: true,
		}
	}

	fn byte_range(&mut self, lo: Rune, hi: Rune, foldcase: bool) -> Frag {
		match self.alloc(Inst::byte_range(lo, hi, foldcase, 0)) {
			Some(id) => Frag {
				begin: id,
				end: PatchList::mk(id << 1),
				nullable: false,
			},
			None => Frag::default(),
		}
	}

	/// A fragment of one instruction with an open out: a `Nop` or an `EmptyWidth`, both nullable.
	fn single(&mut self, op: InstOp) -> Frag {
		match self.alloc(Inst {
			op,
			..Inst::default()
		}) {
			Some(id) => Frag {
				begin: id,
				end: PatchList::mk(id << 1),
				nullable: true,
			},
			None => Frag::default(),
		}
	}

	fn nop(&mut self) -> Frag {
		self.single(InstOp::Nop)
	}

	fn match_(&mut self) -> Frag {
		match self.alloc(Inst {
			op: InstOp::Match,
			..Inst::default()
		}) {
			Some(id) => Frag {
				begin: id,
				end: PatchList::default(),
				nullable: false,
			},
			None => Frag::default(),
		}
	}

	fn capture(&mut self, a: Frag) -> Frag {
		if is_no_match(a) {
			return Frag::default();
		}
		let Some(id) = self.alloc_inst(2) else {
			return Frag::default();
		};
		self.inst[id as usize] = Inst {
			op: InstOp::Capture,
			out: a.begin,
			..Inst::default()
		};
		self.inst[id as usize + 1] = Inst {
			op: InstOp::Capture,
			..Inst::default()
		};
		self.patch(a.end, id + 1);
		Frag {
			begin: id,
			end: PatchList::mk((id + 1) << 1),
			nullable: a.nullable,
		}
	}

	fn begin_range(&mut self) {
		self.rune_cache.clear();
		self.rune_range = Frag::default();
	}

	fn uncached_rune_byte_suffix(&mut self, lo: u8, hi: u8, foldcase: bool, next: u32) -> u32 {
		let frag = self.byte_range(Rune::from(lo), Rune::from(hi), foldcase);
		if next != 0 {
			self.patch(frag.end, next);
		} else {
			self.rune_range.end = self.append(self.rune_range.end, frag.end);
		}
		frag.begin
	}

	fn rune_cache_key(lo: u8, hi: u8, foldcase: bool, next: u32) -> u64 {
		(u64::from(next) << 17) | (u64::from(lo) << 9) | (u64::from(hi) << 1) | u64::from(foldcase)
	}

	fn cached_rune_byte_suffix(&mut self, lo: u8, hi: u8, foldcase: bool, next: u32) -> u32 {
		let key = Self::rune_cache_key(lo, hi, foldcase, next);
		if let Some(&id) = self.rune_cache.get(&key) {
			return id;
		}
		let id = self.uncached_rune_byte_suffix(lo, hi, foldcase, next);
		self.rune_cache.insert(key, id);
		id
	}

	fn is_cached_rune_byte_suffix(&self, id: u32) -> bool {
		let inst = &self.inst[id as usize];
		let key = Self::rune_cache_key(inst.lo, inst.hi, inst.foldcase, inst.out);
		self.rune_cache.contains_key(&key)
	}

	fn add_suffix(&mut self, id: u32) {
		if self.failed {
			return;
		}
		if self.rune_range.begin == 0 {
			self.rune_range.begin = id;
			return;
		}
		if self.encoding == Encoding::Utf8 {
			self.rune_range.begin = self.add_suffix_recursive(self.rune_range.begin, id);
			return;
		}
		self.rune_range.begin = self
			.alloc(Inst {
				op: InstOp::Alt,
				out: self.rune_range.begin,
				out1: id,
				..Inst::default()
			})
			.unwrap_or(0);
	}

	fn add_suffix_recursive(&mut self, mut root: u32, id: u32) -> u32 {
		let Some((frag_begin, frag_head)) = self.find_byte_range(root, id) else {
			return self
				.alloc(Inst {
					op: InstOp::Alt,
					out: root,
					out1: id,
					..Inst::default()
				})
				.unwrap_or(0);
		};
		let mut br = if frag_head == 0 {
			root
		} else if frag_head & 1 != 0 {
			self.inst[frag_begin as usize].out1
		} else {
			self.inst[frag_begin as usize].out
		};
		if self.is_cached_rune_byte_suffix(br) {
			// Cached suffixes are shared, so clone the head and point its parent at the clone.
			let head = self.inst[br as usize];
			let Some(clone) = self.alloc(Inst::byte_range(
				Rune::from(head.lo),
				Rune::from(head.hi),
				head.foldcase,
				head.out,
			)) else {
				return 0;
			};
			br = clone;
			if frag_head == 0 {
				root = br;
			} else if frag_head & 1 != 0 {
				self.inst[frag_begin as usize].out1 = br;
			} else {
				self.inst[frag_begin as usize].out = br;
			}
		}
		let out = self.inst[id as usize].out;
		if !self.is_cached_rune_byte_suffix(id) {
			// The head is the most recent instruction; free it instead of leaving it unreachable.
			debug_assert_eq!(id as usize, self.inst.len() - 1);
			self.inst.pop();
		}
		let out = self.add_suffix_recursive(self.inst[br as usize].out, out);
		if out == 0 {
			return 0;
		}
		self.inst[br as usize].out = out;
		root
	}

	fn byte_range_equal(&self, id1: u32, id2: u32) -> bool {
		let (a, b) = (&self.inst[id1 as usize], &self.inst[id2 as usize]);
		a.lo == b.lo && a.hi == b.hi && a.foldcase == b.foldcase
	}

	/// `FindByteRange` of a forward program: the parent of a byte range equal to `id` (its begin and patch head,
	/// head 0 for `root` itself), looking only at the last alternative.
	fn find_byte_range(&self, root: u32, id: u32) -> Option<(u32, u32)> {
		let inst = &self.inst[root as usize];
		if inst.op == InstOp::ByteRange {
			return self.byte_range_equal(root, id).then_some((root, 0));
		}
		(inst.op == InstOp::Alt && self.byte_range_equal(inst.out1, id))
			.then_some((root, (root << 1) | 1))
	}

	fn add_rune_range(&mut self, lo: Rune, hi: Rune, foldcase: bool) {
		match self.encoding {
			Encoding::Latin1 => {
				if lo > hi || lo > 0xFF {
					return;
				}
				let suffix =
					self.uncached_rune_byte_suffix(byte(lo), byte(hi.min(0xFF)), foldcase, 0);
				self.add_suffix(suffix);
			}
			Encoding::Utf8 => self.add_rune_range_utf8(lo, hi, foldcase),
		}
	}

	fn add_80_10ffff(&mut self) {
		let cont1 = self.uncached_rune_byte_suffix(0x80, 0xBF, false, 0);
		let id = self.uncached_rune_byte_suffix(0xC2, 0xDF, false, cont1);
		self.add_suffix(id);
		let cont2 = self.uncached_rune_byte_suffix(0x80, 0xBF, false, cont1);
		let id = self.uncached_rune_byte_suffix(0xE0, 0xEF, false, cont2);
		self.add_suffix(id);
		let cont3 = self.uncached_rune_byte_suffix(0x80, 0xBF, false, cont2);
		let id = self.uncached_rune_byte_suffix(0xF0, 0xF4, false, cont3);
		self.add_suffix(id);
	}

	fn add_rune_range_utf8(&mut self, lo: Rune, hi: Rune, foldcase: bool) {
		const UTF_MAX: u32 = 4;
		if lo > hi {
			return;
		}
		if lo == 0x80 && hi == 0x0010_FFFF {
			return self.add_80_10ffff();
		}
		// Split into ranges of one encoded length.
		for len in 1..UTF_MAX {
			let max = if len == 1 {
				0x7F
			} else {
				(1 << (8 - (len + 1) + 6 * (len - 1))) - 1
			};
			if lo <= max && max < hi {
				self.add_rune_range_utf8(lo, max, foldcase);
				self.add_rune_range_utf8(max + 1, hi, foldcase);
				return;
			}
		}
		if hi < 0x80 {
			let suffix = self.uncached_rune_byte_suffix(byte(lo), byte(hi), foldcase, 0);
			return self.add_suffix(suffix);
		}
		// Split into ranges that agree on the leading bytes.
		for i in 1..UTF_MAX {
			let m: Rune = (1 << (6 * i)) - 1;
			if (lo & !m) != (hi & !m) {
				if (lo & m) != 0 {
					self.add_rune_range_utf8(lo, lo | m, foldcase);
					self.add_rune_range_utf8((lo | m) + 1, hi, foldcase);
					return;
				}
				if (hi & m) != m {
					self.add_rune_range_utf8(lo, (hi & !m) - 1, foldcase);
					self.add_rune_range_utf8(hi & !m, hi, foldcase);
					return;
				}
			}
		}
		let (mut ulo, mut uhi) = (Vec::with_capacity(4), Vec::with_capacity(4));
		encode_rune(lo, &mut ulo);
		encode_rune(hi, &mut uhi);
		let n = ulo.len();
		let mut id = 0;
		for i in (0..n).rev() {
			// Cache the last continuation byte and inner byte ranges, not the leading byte.
			id = if i == n - 1 || (ulo[i] < uhi[i] && i != 0) {
				self.cached_rune_byte_suffix(ulo[i], uhi[i], false, id)
			} else {
				self.uncached_rune_byte_suffix(ulo[i], uhi[i], false, id)
			};
		}
		self.add_suffix(id);
	}

	fn literal(&mut self, r: Rune, foldcase: bool) -> Frag {
		if self.encoding == Encoding::Latin1 || r < 0x80 {
			return self.byte_range(r, r, foldcase);
		}
		let mut bytes = Vec::with_capacity(4);
		encode_rune(r, &mut bytes);
		let mut frag = self.byte_range(Rune::from(bytes[0]), Rune::from(bytes[0]), false);
		for &byte in &bytes[1..] {
			let next = self.byte_range(Rune::from(byte), Rune::from(byte), false);
			frag = self.cat(frag, next);
		}
		frag
	}

	fn char_class(&mut self, re: Id) -> Frag {
		let cc = self.arena[re].cc();
		if cc.is_empty() {
			self.failed = true;
			return Frag::default();
		}
		// A class that behaves the same on A-Z as on a-z keeps only its lower-case ranges, folding case.
		let foldascii = cc.folds_ascii();
		self.begin_range();
		for &(lo, hi) in cc.ranges() {
			let (a, z) = (Rune::from(b'A'), Rune::from(b'z'));
			if foldascii && a <= lo && hi <= Rune::from(b'Z') {
				continue;
			}
			let fold = foldascii
				&& !((lo <= a && z <= hi)
					|| hi < a
					|| z < lo
					|| (Rune::from(b'Z') < lo && hi < Rune::from(b'a')));
			self.add_rune_range(lo, hi, fold);
		}
		self.rune_range
	}
}

impl Walker for Compiler<'_> {
	type Arg = Frag;

	fn arena(&self) -> &Arena {
		self.arena
	}

	fn post_visit(&mut self, re: Id, _parent: &Frag, _pre: Frag, children: Vec<Frag>) -> Frag {
		if self.failed {
			return Frag::default();
		}
		let node = &self.arena[re];
		let nongreedy = node.flags & NON_GREEDY != 0;
		let foldcase = node.flags & FOLD_CASE != 0;
		match node.op {
			Op::NoMatch => Frag::default(),
			Op::EmptyMatch => self.nop(),
			Op::Concat => {
				let mut frag = children[0];
				for &child in &children[1..] {
					frag = self.cat(frag, child);
				}
				frag
			}
			Op::Alternate => {
				let mut frag = children[0];
				for &child in &children[1..] {
					frag = self.alt(frag, child);
				}
				frag
			}
			Op::Star => self.star(children[0], nongreedy),
			Op::Plus => self.plus(children[0], nongreedy),
			Op::Quest => self.quest(children[0], nongreedy),
			Op::Literal => self.literal(node.rune, foldcase),
			Op::LiteralString => {
				if node.runes.is_empty() {
					return self.nop();
				}
				let mut frag = Frag::default();
				for (index, &rune) in node.runes.iter().enumerate() {
					let next = self.literal(rune, foldcase);
					frag = if index == 0 {
						next
					} else {
						self.cat(frag, next)
					};
				}
				frag
			}
			Op::AnyChar => {
				self.begin_range();
				self.add_rune_range(0, RUNE_MAX, false);
				self.rune_range
			}
			Op::AnyByte => self.byte_range(0x00, 0xFF, false),
			Op::CharClass => self.char_class(re),
			Op::Capture => {
				if node.cap < 0 {
					children[0]
				} else {
					self.capture(children[0])
				}
			}
			Op::BeginLine
			| Op::EndLine
			| Op::BeginText
			| Op::EndText
			| Op::WordBoundary
			| Op::NoWordBoundary => self.single(InstOp::EmptyWidth),
			Op::Repeat | Op::LeftParen | Op::VerticalBar => {
				self.failed = true;
				Frag::default()
			}
		}
	}

	fn short_visit(&mut self, _re: Id, _parent: &Frag) -> Frag {
		self.failed = true;
		Frag::default()
	}
}

/// `IsAnchorStart` (`first`) or `IsAnchorEnd`: removes a leading `\A` or trailing `\z` and reports it.
fn remove_anchor(arena: &mut Arena, re: &mut Id, depth: u32, first: bool) -> bool {
	if depth >= 4 {
		return false;
	}
	let node = &arena[*re];
	let flags = node.flags;
	match node.op {
		Op::Concat if !node.subs.is_empty() => {
			let index = if first { 0 } else { node.subs.len() - 1 };
			let mut sub = node.subs[index];
			if remove_anchor(arena, &mut sub, depth + 1, first) {
				let mut subs = arena[*re].subs.clone();
				subs[index] = sub;
				*re = arena.concat(subs, flags);
				return true;
			}
			false
		}
		Op::Capture => {
			let cap = node.cap;
			let mut sub = node.subs[0];
			if remove_anchor(arena, &mut sub, depth + 1, first) {
				*re = arena.capture(sub, flags, cap);
				return true;
			}
			false
		}
		Op::BeginText if first => {
			*re = arena.literal_string(&[], flags);
			true
		}
		Op::EndText if !first => {
			*re = arena.literal_string(&[], flags);
			true
		}
		_ => false,
	}
}

/// A flattened RE2 program: lists of instructions, each ending with a `last` one.
#[derive(Clone, Debug)]
pub(super) struct Prog {
	pub(super) inst: Vec<Inst>,
	pub(super) start: u32,
}

/// `Regexp::CompileToProg`; `None` when the program exceeds `max_mem` or a walk runs out of visits.
pub(super) fn compile(arena: &mut Arena, re: Id, max_mem: i64) -> Option<Prog> {
	let max_ninst = if max_mem <= 0 {
		100_000
	} else if max_mem <= SIZEOF_PROG {
		0
	} else {
		((max_mem - SIZEOF_PROG) / SIZEOF_INST)
			.min(1 << 24)
			.min(MAX_INST)
	};
	let encoding = if arena[re].flags & LATIN1 != 0 {
		Encoding::Latin1
	} else {
		Encoding::Utf8
	};
	let mut sre = simplify(arena, re)?;
	let anchor_start = remove_anchor(arena, &mut sre, 0, true);
	remove_anchor(arena, &mut sre, 0, false);
	let mut compiler = Compiler {
		arena,
		inst: vec![Inst {
			op: InstOp::Fail,
			..Inst::default()
		}],
		max_ninst,
		failed: false,
		encoding,
		rune_cache: HashMap::new(),
		rune_range: Frag::default(),
	};
	let (all, _) = walk(&mut compiler, sre, Frag::default(), 2 * max_ninst, false);
	if compiler.failed {
		return None;
	}
	let matched = compiler.match_();
	let all = compiler.cat(all, matched);
	let start = all.begin;
	let mut start_unanchored = start;
	if !anchor_start {
		let any_byte = compiler.byte_range(0x00, 0xFF, false);
		let dot_star = compiler.star(any_byte, true);
		start_unanchored = compiler.cat(dot_star, all).begin;
	}
	if compiler.failed {
		return None;
	}
	let mut inst = compiler.inst;
	if start == 0 && start_unanchored == 0 {
		inst.truncate(1);
	}
	optimize(&mut inst, start);
	let prog = flatten(&inst, start, start_unanchored);
	Some(prog)
}

/// An insertion-ordered set of instruction ids (RE2's `SparseSet` as a work queue).
struct Workq {
	order: Vec<u32>,
	member: Vec<bool>,
}

impl Workq {
	fn new(size: usize) -> Self {
		Workq {
			order: Vec::new(),
			member: vec![false; size],
		}
	}

	fn contains(&self, id: u32) -> bool {
		self.member[id as usize]
	}

	fn insert(&mut self, id: u32) {
		if !self.member[id as usize] {
			self.member[id as usize] = true;
			self.order.push(id);
		}
	}

	fn clear(&mut self) {
		for &id in &self.order {
			self.member[id as usize] = false;
		}
		self.order.clear();
	}
}

/// `Prog::Optimize`: skips `Nop`s and marks `.*`-then-match loops as `AltMatch`.
fn optimize(inst: &mut [Inst], start: u32) {
	fn skip_nops(inst: &[Inst], mut id: u32) -> u32 {
		while id != 0 && inst[id as usize].op == InstOp::Nop {
			id = inst[id as usize].out;
		}
		id
	}
	fn is_match(inst: &[Inst], mut id: u32) -> bool {
		loop {
			match inst[id as usize].op {
				InstOp::Capture | InstOp::Nop => id = inst[id as usize].out,
				InstOp::Match => return true,
				_ => return false,
			}
		}
	}
	let mut q = Workq::new(inst.len());
	let add = |q: &mut Workq, id: u32| {
		if id != 0 {
			q.insert(id);
		}
	};
	add(&mut q, start);
	let mut index = 0;
	while index < q.order.len() {
		let id = q.order[index] as usize;
		index += 1;
		inst[id].out = skip_nops(inst, inst[id].out);
		add(&mut q, inst[id].out);
		if inst[id].op == InstOp::Alt {
			inst[id].out1 = skip_nops(inst, inst[id].out1);
			add(&mut q, inst[id].out1);
		}
	}
	q.clear();
	add(&mut q, start);
	let mut index = 0;
	while index < q.order.len() {
		let id = q.order[index];
		index += 1;
		let ip = inst[id as usize];
		add(&mut q, ip.out);
		if ip.op != InstOp::Alt {
			continue;
		}
		add(&mut q, ip.out1);
		let loops = |j: u32| {
			let j = &inst[j as usize];
			j.op == InstOp::ByteRange && j.out == id && j.lo == 0x00 && j.hi == 0xFF
		};
		if (loops(ip.out) && is_match(inst, ip.out1)) || (is_match(inst, ip.out) && loops(ip.out1))
		{
			inst[id as usize].op = InstOp::AltMatch;
		}
	}
}

/// RE2's `SparseArray<int>`: values by index, iterated in insertion order.
struct SparseArray {
	dense: Vec<(u32, u32)>,
	position: Vec<u32>,
}

impl SparseArray {
	const ABSENT: u32 = u32::MAX;

	fn new(size: usize) -> Self {
		SparseArray {
			dense: Vec::new(),
			position: vec![Self::ABSENT; size],
		}
	}

	fn has(&self, index: u32) -> bool {
		self.position[index as usize] != Self::ABSENT
	}

	fn get(&self, index: u32) -> u32 {
		self.dense[self.position[index as usize] as usize].1
	}

	fn set_new(&mut self, index: u32, value: u32) {
		self.position[index as usize] = self.dense.len() as u32;
		self.dense.push((index, value));
	}

	/// Inserts `index` with the next value, if absent.
	fn add(&mut self, index: u32) {
		if !self.has(index) {
			self.set_new(index, self.dense.len() as u32);
		}
	}
}

/// First pass of `Prog::Flatten`: successor roots and their predecessors.
fn mark_successor_roots(
	inst: &[Inst],
	start: u32,
	start_unanchored: u32,
	rootmap: &mut SparseArray,
	predmap: &mut SparseArray,
	predvec: &mut Vec<Vec<u32>>,
) {
	let mut reachable = Workq::new(inst.len());
	let mut stack = vec![start_unanchored];
	rootmap.add(0);
	rootmap.add(start_unanchored);
	rootmap.add(start);
	while let Some(mut id) = stack.pop() {
		while !reachable.contains(id) {
			reachable.insert(id);
			let ip = inst[id as usize];
			match ip.op {
				InstOp::AltMatch | InstOp::Alt => {
					for out in [ip.out, ip.out1] {
						if !predmap.has(out) {
							predmap.set_new(out, predvec.len() as u32);
							predvec.push(Vec::new());
						}
						predvec[predmap.get(out) as usize].push(id);
					}
					stack.push(ip.out1);
					id = ip.out;
				}
				InstOp::ByteRange | InstOp::Capture | InstOp::EmptyWidth => {
					rootmap.add(ip.out);
					id = ip.out;
				}
				InstOp::Nop => id = ip.out,
				InstOp::Match | InstOp::Fail => break,
			}
		}
	}
}

/// Second pass of `Prog::Flatten`: roots with predecessors outside their dominating root.
fn add_dominator_roots(
	inst: &[Inst],
	start: u32,
	start_unanchored: u32,
	rootmap: &mut SparseArray,
	predmap: &SparseArray,
	predvec: &[Vec<u32>],
) {
	let mut reachable = Workq::new(inst.len());
	let mut stack = Vec::new();
	let mut sorted: Vec<u32> = rootmap.dense.iter().map(|&(index, _)| index).collect();
	sorted.sort_unstable();
	for &root in sorted[1..].iter().rev() {
		if root == start_unanchored || root == start {
			continue;
		}
		reachable.clear();
		stack.clear();
		stack.push(root);
		while let Some(mut id) = stack.pop() {
			while !reachable.contains(id) {
				reachable.insert(id);
				if id != root && rootmap.has(id) {
					break;
				}
				let ip = inst[id as usize];
				match ip.op {
					InstOp::AltMatch | InstOp::Alt => {
						stack.push(ip.out1);
						id = ip.out;
					}
					InstOp::Nop => id = ip.out,
					_ => break,
				}
			}
		}
		for index in 0..reachable.order.len() {
			let id = reachable.order[index];
			if predmap.has(id)
				&& predvec[predmap.get(id) as usize]
					.iter()
					.any(|&pred| !reachable.contains(pred))
			{
				rootmap.add(id);
			}
		}
	}
}

/// `Prog::Flatten`: turns the program into lists of non-`Alt` instructions, one list per root, numbered in the
/// order of the roots, which are the fail instruction, the starts, and the targets of consuming and
/// empty-width instructions plus instructions reached from outside their dominating root.
fn flatten(inst: &[Inst], start: u32, start_unanchored: u32) -> Prog {
	let size = inst.len();
	let mut reachable = Workq::new(size);
	let mut stack: Vec<u32> = Vec::new();
	let mut rootmap = SparseArray::new(size);
	let mut predmap = SparseArray::new(size);
	let mut predvec: Vec<Vec<u32>> = Vec::new();
	mark_successor_roots(
		inst,
		start,
		start_unanchored,
		&mut rootmap,
		&mut predmap,
		&mut predvec,
	);
	add_dominator_roots(
		inst,
		start,
		start_unanchored,
		&mut rootmap,
		&predmap,
		&predvec,
	);
	// Third pass: emit the lists, with outs as root ids.
	let mut flatmap = vec![0u32; rootmap.dense.len()];
	let mut flat: Vec<Inst> = Vec::with_capacity(size);
	for &(root, value) in &rootmap.dense {
		flatmap[value as usize] = flat.len() as u32;
		reachable.clear();
		stack.clear();
		stack.push(root);
		while let Some(mut id) = stack.pop() {
			while !reachable.contains(id) {
				reachable.insert(id);
				if id != root && rootmap.has(id) {
					flat.push(Inst {
						op: InstOp::Nop,
						out: rootmap.get(id),
						..Inst::default()
					});
					break;
				}
				let ip = inst[id as usize];
				match ip.op {
					InstOp::AltMatch | InstOp::Alt => {
						if ip.op == InstOp::AltMatch {
							let next = flat.len() as u32 + 1;
							flat.push(Inst {
								op: InstOp::AltMatch,
								out: next,
								out1: next + 1,
								..Inst::default()
							});
						}
						stack.push(ip.out1);
						id = ip.out;
					}
					InstOp::ByteRange | InstOp::Capture | InstOp::EmptyWidth => {
						flat.push(Inst {
							out: rootmap.get(ip.out),
							..ip
						});
						break;
					}
					InstOp::Nop => id = ip.out,
					InstOp::Match | InstOp::Fail => {
						flat.push(ip);
						break;
					}
				}
			}
		}
		flat.last_mut().expect("a list").last = true;
	}
	// Fourth pass: outs as flat ids.
	for ip in &mut flat {
		if ip.op != InstOp::AltMatch {
			ip.out = flatmap[ip.out as usize];
		}
	}
	let start = match (start_unanchored, start == start_unanchored) {
		(0, _) => 0,
		(_, true) => flatmap[1],
		(_, false) => flatmap[2],
	};
	Prog { inst: flat, start }
}
