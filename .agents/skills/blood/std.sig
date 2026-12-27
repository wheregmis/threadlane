# Every public definition in std/ (bind, cli and ws included; abi lives in pkg/abi), one line each, qualified by its
# namespace. This is an index for rg, not a reference: find a name with
# rg -i 'WORD' skills/blood/std.sig, then read the definition (its /// docs, its attributes)
# in std/ in this repo. Service and trait ops are qualified with their owner's name.
# priv definitions, std.rt internals and test files are not shown.
# Regenerate after editing std/: blood-dev gen-std-sig > skills/blood/std.sig
fn std.Map.union_with<K: std.Eq + std.Hash, V>(move a: Map<K, V>, move b: Map<K, V>, combine: (move V, move V) -> V fails E,) -> Map<K, V> fails E
fn std.Map.intersection_with<K: std.Eq + std.Hash, V, W, U>(move a: Map<K, V>, move b: Map<K, W>, combine: (move V, move W) -> U fails E,) -> Map<K, U> fails E
fn std.Map.difference<K: std.Eq + std.Hash, V, W>(move a: Map<K, V>, b: Map<K, W>) -> Map<K, V>
fn std.Map.map_values<K, V, U>(move m: Map<K, V>, f: (move V) -> U fails E,) -> Map<K, U> fails E
fn std.Map.filter<K, V>(move m: Map<K, V>, pred: (K, V) -> bool fails E,) -> Map<K, V> fails E
fn std.Set.append<T: std.Eq + std.Hash>(mut s: Set<T>, move other: Set<T>)
fn std.Set.union<T: std.Eq + std.Hash>(move a: Set<T>, move b: Set<T>) -> Set<T>
fn std.Set.intersection<T: std.Eq + std.Hash>(move a: Set<T>, move b: Set<T>) -> Set<T>
fn std.Set.difference<T: std.Eq + std.Hash>(move a: Set<T>, b: Set<T>) -> Set<T>
fn std.Set.symmetric_difference<T: std.Eq + std.Hash>(move a: Set<T>, move b: Set<T>) -> Set<T>
fn std.Set.is_subset<T: std.Eq + std.Hash>(a: Set<T>, b: Set<T>) -> bool
fn std.Set.is_superset<T: std.Eq + std.Hash>(a: Set<T>, b: Set<T>) -> bool
fn std.Set.is_disjoint<T: std.Eq + std.Hash>(a: Set<T>, b: Set<T>) -> bool
trait std.arena.Ordinal
fn std.arena.Ordinal.of(value: u64) -> Self from {}
fn std.arena.Ordinal.index(id: Self) -> u64
fn std.arena.narrow_u8(value: u64) -> u8 requires value <= 255u64
fn std.arena.narrow_u16(value: u64) -> u16 requires value <= 65535u64
fn std.arena.narrow_u32(value: u64) -> u32 requires value <= std.u32.MAX_U64
fn std.arena.check_ordinal_bound(value: u64, count: u64) requires value < count
fn std.meta.derive_ordinal(s: std.meta.Schema) -> std.meta.DerivePlan
struct std.arena.Arena<Id, T> { .. }
fn std.arena.Arena.new<Id, T>() -> Arena<Id, T>
fn std.arena.Arena.with_capacity<Id, T>(cap: u64) -> Arena<Id, T>
fn std.arena.Arena.filled<Id, T>(n: u64, move value: T) -> Arena<Id, T>
fn std.arena.Arena.from_vec<Id, T>(move vec: Vec<T>) -> Arena<Id, T>
fn std.arena.Arena.len<Id, T>(a: Arena<Id, T>) -> u64
fn std.arena.Arena.is_empty<Id, T>(a: Arena<Id, T>) -> bool
fn std.arena.Arena.alloc<Id: Ordinal, T>(mut a: Arena<Id, T>, move value: T) -> Id
fn std.arena.Arena.contains<Id: Ordinal, T>(a: Arena<Id, T>, id: Id) -> bool
fn std.arena.Arena.get<Id: Ordinal, T: std.Clone>(a: Arena<Id, T>, id: Id) -> Option<T>
fn std.arena.Arena.get_view<Id: Ordinal, T>(a: Arena<Id, T>, id: Id) -> std.Option<view T>
fn std.arena.Arena.at<Id: Ordinal, T: std.Clone>(a: Arena<Id, T>, id: Id) -> T
fn std.arena.Arena.at_view<I: Ordinal, T>(a: Arena<I, T>, id: I) -> view T from { a }
fn std.arena.Arena.set<Id: Ordinal, T>(mut a: Arena<Id, T>, id: Id, move value: T) fails { NotFound }
fn std.arena.Arena.set_at<Id: Ordinal, T>(mut a: Arena<Id, T>, id: Id, move value: T)
fn std.arena.Arena.update<I: Ordinal, T>(mut a: Arena<I, T>, id: I, f: (mut T) -> () fails E,) fails { NotFound, E }
fn std.arena.Arena.update_at<I: Ordinal, T>(mut a: Arena<I, T>, id: I, f: (mut T) -> () fails E,) fails E
fn std.arena.Arena.ensure_for<Id: Ordinal, T: std.Clone>(mut a: Arena<Id, T>, id: Id, fill: T)
fn std.arena.Arena.clear<Id, T>(mut a: Arena<Id, T>)
fn std.arena.Arena.truncate<Id, T>(mut a: Arena<Id, T>, len: u64)
fn std.arena.Arena.next_id<Id: Ordinal, T>(a: Arena<Id, T>) -> Id
fn std.arena.Arena.first_id<Id: Ordinal, T>(a: Arena<Id, T>) -> Option<Id>
fn std.arena.Arena.last_id<Id: Ordinal, T>(a: Arena<Id, T>) -> Option<Id>
fn std.arena.Arena.ids<Id: Ordinal, T>(a: Arena<Id, T>) -> Vec<Id>
fn std.arena.Arena.values<Id, T: std.Clone>(a: Arena<Id, T>) -> Vec<T>
fn std.arena.Arena.values_view<I, T>(a: Arena<I, T>) -> [T]
impl<Id, T: std.Eq> std.Eq for Arena<Id, T>
impl<Id, T: bind.Pack> bind.Pack for Arena<Id, T>
struct std.arena.SlabArena { .. }
fn std.arena.SlabArena.new() -> SlabArena
fn std.arena.SlabArena.with_min_bytes(min_bytes: u64) -> SlabArena
fn std.arena.SlabArena.alloc_bytes(mut s: SlabArena, bytes: u64, align: u64) -> u64
fn std.arena.SlabArena.reset(mut s: SlabArena)
fn std.arena.SlabArena.free(move s: SlabArena)
fn std.arena.SlabArena.segments(s: SlabArena) -> u64
fn std.arena.SlabArena.used(s: SlabArena) -> u64
fn std.arena.SlabArena.capacity(s: SlabArena) -> u64
service std.test.Asserts
fn std.test.Asserts.check(site: u64, ok: bool)
layer std.test.RecordAsserts: std.test.Asserts
fn std.test.fail_msg_tag(label: str) -> str needs { std.test.Asserts }
fn std.test.assert_msg_tag(ok: bool, label: str) -> str needs { std.test.Asserts }
fn std.test.fail_msg(label: str) needs { std.test.Asserts }
fn std.test.skip(reason: str) needs { std.test.Asserts }
fn std.test.fail_tagged(tag: u64, label: str) needs { std.test.Asserts }
fn std.test.assert_msg(ok: bool, label: str) needs { std.test.Asserts }
fn std.test.assert_eq_str(label: str, got: str, want: str) needs { std.test.Asserts }
fn std.test.assert_eq<T: std.Eq>(label: str, got: T, want: T) needs { std.test.Asserts }
fn std.test.expect(got: str, content: str) needs { std.test.Asserts }
fn std.test.expect_at(got: str, content: str, site: u64) needs { std.test.Asserts }
struct std.bigint.BigInt { .. }
const std.bigint.MAX_LIMBS: u64 = 8_388_608
fn std.bigint.BigInt.zero() -> BigInt
fn std.bigint.BigInt.one() -> BigInt
fn std.bigint.BigInt.from_u64(n: u64) -> BigInt
fn std.bigint.BigInt.from_i64(n: i64) -> BigInt
fn std.bigint.BigInt.is_zero(x: BigInt) -> bool
fn std.bigint.BigInt.is_neg(x: BigInt) -> bool
fn std.bigint.BigInt.is_pos(x: BigInt) -> bool
fn std.bigint.BigInt.bit_len(x: BigInt) -> u64
fn std.bigint.BigInt.parse_radix(s: str, radix: u32) -> BigInt fails { std.Malformed } requires radix >= 2 && radix <= 36
fn std.bigint.BigInt.parse(s: str) -> BigInt fails { std.Malformed }
fn std.bigint.BigInt.to_i64_checked(x: BigInt) -> i64 fails { std.Overflow }
fn std.bigint.BigInt.to_u64_checked(x: BigInt) -> u64 fails { std.Overflow }
fn std.bigint.BigInt.to_i64_wrapping(x: BigInt) -> i64
fn std.bigint.BigInt.to_u64_wrapping(x: BigInt) -> u64
fn std.bigint.BigInt.to_f64(x: BigInt) -> f64
fn std.bigint.BigInt.to_str_radix(x: BigInt, radix: u32) -> str requires radix >= 2 && radix <= 36
fn std.bigint.BigInt.to_str(x: BigInt) -> str
fn std.bigint.BigInt.neg(x: BigInt) -> BigInt
fn std.bigint.BigInt.abs(x: BigInt) -> BigInt
fn std.bigint.BigInt.add(a: BigInt, b: BigInt) -> BigInt
fn std.bigint.BigInt.sub(a: BigInt, b: BigInt) -> BigInt
impl std.Eq for std.bigint.BigInt
impl std.Ord for std.bigint.BigInt
impl std.Hash for std.bigint.BigInt
impl std.Show for std.bigint.BigInt
impl std.Default for std.bigint.BigInt
fn std.bigint.BigInt.mul(a: BigInt, b: BigInt) -> BigInt
fn std.bigint.BigInt.div_rem(a: BigInt, b: BigInt) -> (BigInt, BigInt) fails { std.DivByZero }
fn std.bigint.BigInt.div(a: BigInt, b: BigInt) -> BigInt fails { std.DivByZero }
fn std.bigint.BigInt.rem(a: BigInt, b: BigInt) -> BigInt fails { std.DivByZero }
fn std.bigint.BigInt.pow(base: BigInt, exp: u32) -> BigInt requires exp == 0 || base.bit_len() <= 1 || (base.bit_len() <= MAX_LIMBS * 64 && exp.to_u64() <= (MAX_LIMBS * 64) / base.bit_len())
fn std.bigint.BigInt.shl(x: BigInt, bits: u64) -> BigInt requires x.is_zero() || bits == 0 || (bits <= MAX_LIMBS * 64 && x.bit_len() <= MAX_LIMBS * 64 - bits)
fn std.bigint.BigInt.shr(x: BigInt, bits: u64) -> BigInt
fn std.bigint.BigInt.bit_not(x: BigInt) -> BigInt
fn std.bigint.BigInt.bit_and(a: BigInt, b: BigInt) -> BigInt
fn std.bigint.BigInt.bit_or(a: BigInt, b: BigInt) -> BigInt
fn std.bigint.BigInt.bit_xor(a: BigInt, b: BigInt) -> BigInt
struct bind.Reader { at: u64, depth: u64, .. }
fn bind.reader_with_budget(at: u64, budget: u64, empty_budget: u64) -> Reader
fn bind.remaining_budget(r: Reader) -> u64
const bind.MAX_PACK_BYTES: u64 = 16_777_216
struct bind.TooLarge { len: u64, limit: u64 }
fn bind.reader_with_limit(bytes: [u8], limit: u64) -> Reader fails { TooLarge }
fn bind.reader(bytes: [u8]) -> Reader fails { TooLarge }
fn bind.finished(bytes: [u8], r: Reader) fails { Malformed }
fn bind.expect_header(bytes: [u8], mut r: Reader, magic: [u8], version: u8) fails { Malformed }
fn bind.enter(mut r: Reader) fails { Malformed }
fn bind.enter_record(mut r: Reader, cost: u64) fails { Malformed }
fn bind.leave(mut r: Reader)
fn bind.charge(mut r: Reader, n: u64) fails { Malformed }
fn bind.byte(bytes: [u8], mut r: Reader) -> u8 fails { Malformed }
trait bind.Pack
fn bind.Pack.pack(x: Self, mut out: buf<u8>)
fn bind.Pack.unpack(bytes: [u8], mut r: Reader) -> Self from {} fails { Malformed }
impl bind.Pack for u64
fn bind.pack_u8_buf(x: buf<u8>, mut out: buf<u8>)
fn bind.unpack_u8_buf(bytes: [u8], mut r: Reader) -> buf<u8> fails { Malformed }
fn bind.pack_u8_vec(x: Vec<u8>, mut out: buf<u8>)
fn bind.unpack_u8_vec(bytes: [u8], mut r: Reader) -> Vec<u8> fails { Malformed }
fn bind.open_vec_header<T>(bytes: [u8], mut r: Reader) -> u64 fails { Malformed }
fn bind.open_vec_buf<T>(bytes: [u8], mut r: Reader, mut out_count: u64) -> buf<T> fails { Malformed }
fn bind.charge_empty_item(mut r: Reader, start: u64, before: u64) fails { Malformed }
impl<T: Pack> bind.Pack for buf<T>
impl<T: Pack> bind.Pack for Vec<T>
impl<K: std.Eq + std.Hash + std.Ord + Pack, V: Pack> bind.Pack for Map<K, V>
impl<T: std.Eq + std.Hash + std.Ord + Pack> bind.Pack for Set<T>
fn bind.open_tagged(bytes: [u8], mut r: Reader) -> u8 fails { Malformed }
impl<T: Pack> bind.Pack for Option<T>
impl<T: Pack, E: Pack> bind.Pack for Result<T, E>
fn bind.derive.vec_from_buf<T>(move b: buf<T>) -> Vec<T>
fn bind.derive.field_cost(s: std.meta.Schema, fields: Vec<std.meta.Field>, spell: str, path: Vec<u64>) -> u64 fails { std.meta.Refused }
fn bind.derive_pack(s: std.meta.Schema) -> std.meta.DerivePlan
impl bind.Pack for bool
impl bind.Pack for u8
fn bind.unsigned(bytes: [u8], mut r: Reader, max: u64) -> u64 fails { Malformed }
impl bind.Pack for u16
impl bind.Pack for u32
const bind.MAX_VARINT_U64_BYTES: u64 = 10
fn bind.varint_len(x: u64) -> u64
fn bind.put_u64_varint(mut dst: [u8], at: u64, x: u64) -> u64 requires at <= dst.len && dst.len - at >= varint_len(x)
enum bind.VarintStatus { Ok { value: u64, next: u64 }, Truncated, Overflow }
fn bind.read_uleb128(bytes: [u8], at: u64) -> VarintStatus
fn bind.svarint_len(x: i64) -> u64
fn bind.zigzag(x: i64) -> u64
fn bind.unzigzag(n: u64) -> i64
fn bind.signed(bytes: [u8], mut r: Reader, max_bits: u64) -> i64 fails { Malformed }
impl bind.Pack for i8
impl bind.Pack for i16
impl bind.Pack for i32
impl bind.Pack for i64
fn bind.put_le(mut out: buf<u8>, bits: u64, width: u64) requires width <= 8
fn bind.get_le(bytes: [u8], mut r: Reader, width: u64) -> u64 fails { Malformed }
impl bind.Pack for f32
impl bind.Pack for f64
impl bind.Pack for str
impl<A: Pack, B: Pack> bind.Pack for (A, B)
impl<A: Pack, B: Pack, C: Pack> bind.Pack for (A, B, C)
trait std.BitFlags
fn std.BitFlags.to_mask(flag: Self) -> u64
fn std.BitFlags.all_mask() -> u64
fn std.meta.derive_bitflags(s: std.meta.Schema) -> std.meta.DerivePlan
struct std.Flags<E> { .. }
fn std.Flags.empty<E>() -> std.Flags<E>
fn std.Flags.of<E: std.BitFlags>(flag: E) -> std.Flags<E>
fn std.Flags.all<E: std.BitFlags>() -> std.Flags<E>
fn std.Flags.bits<E>(f: std.Flags<E>) -> u64
fn std.Flags.from_bits<E: std.BitFlags>(bits: u64) -> std.Option<std.Flags<E>>
fn std.Flags.from_bits_truncate<E: std.BitFlags>(bits: u64) -> std.Flags<E>
fn std.Flags.is_empty<E>(f: std.Flags<E>) -> bool
fn std.Flags.is_all<E: std.BitFlags>(f: std.Flags<E>) -> bool
fn std.Flags.count<E>(f: std.Flags<E>) -> u64
fn std.Flags.contains<E: std.BitFlags>(f: std.Flags<E>, flag: E) -> bool
fn std.Flags.contains_all<E>(f: std.Flags<E>, other: std.Flags<E>) -> bool
fn std.Flags.intersects<E>(f: std.Flags<E>, other: std.Flags<E>) -> bool
fn std.Flags.with<E: std.BitFlags>(f: std.Flags<E>, flag: E) -> std.Flags<E>
fn std.Flags.without<E: std.BitFlags>(f: std.Flags<E>, flag: E) -> std.Flags<E>
fn std.Flags.insert<E: std.BitFlags>(mut f: std.Flags<E>, flag: E) -> bool
fn std.Flags.remove<E: std.BitFlags>(mut f: std.Flags<E>, flag: E) -> bool
fn std.Flags.toggle<E: std.BitFlags>(mut f: std.Flags<E>, flag: E) -> bool
fn std.Flags.clear<E>(mut f: std.Flags<E>)
fn std.Flags.union<E>(a: std.Flags<E>, b: std.Flags<E>) -> std.Flags<E>
fn std.Flags.intersection<E>(a: std.Flags<E>, b: std.Flags<E>) -> std.Flags<E>
fn std.Flags.difference<E>(a: std.Flags<E>, b: std.Flags<E>) -> std.Flags<E>
fn std.Flags.symmetric_difference<E>(a: std.Flags<E>, b: std.Flags<E>) -> std.Flags<E>
fn std.Flags.complement<E: std.BitFlags>(f: std.Flags<E>) -> std.Flags<E>
impl<E> std.Default for std.Flags<E>
struct std.Flags8<E> { .. }
fn std.Flags8.empty<E>() -> std.Flags8<E>
fn std.Flags8.of<E: std.BitFlags>(flag: E) -> std.Flags8<E>
fn std.Flags8.all<E: std.BitFlags>() -> std.Flags8<E>
fn std.Flags8.bits<E>(f: std.Flags8<E>) -> u8
fn std.Flags8.from_bits<E: std.BitFlags>(bits: u8) -> std.Option<std.Flags8<E>>
fn std.Flags8.from_bits_truncate<E: std.BitFlags>(bits: u8) -> std.Flags8<E>
fn std.Flags8.is_empty<E>(f: std.Flags8<E>) -> bool
fn std.Flags8.is_all<E: std.BitFlags>(f: std.Flags8<E>) -> bool
fn std.Flags8.count<E>(f: std.Flags8<E>) -> u64
fn std.Flags8.contains<E: std.BitFlags>(f: std.Flags8<E>, flag: E) -> bool
fn std.Flags8.contains_all<E>(f: std.Flags8<E>, other: std.Flags8<E>) -> bool
fn std.Flags8.intersects<E>(f: std.Flags8<E>, other: std.Flags8<E>) -> bool
fn std.Flags8.with<E: std.BitFlags>(f: std.Flags8<E>, flag: E) -> std.Flags8<E>
fn std.Flags8.without<E: std.BitFlags>(f: std.Flags8<E>, flag: E) -> std.Flags8<E>
fn std.Flags8.insert<E: std.BitFlags>(mut f: std.Flags8<E>, flag: E) -> bool
fn std.Flags8.remove<E: std.BitFlags>(mut f: std.Flags8<E>, flag: E) -> bool
fn std.Flags8.toggle<E: std.BitFlags>(mut f: std.Flags8<E>, flag: E) -> bool
fn std.Flags8.clear<E>(mut f: std.Flags8<E>)
fn std.Flags8.union<E>(a: std.Flags8<E>, b: std.Flags8<E>) -> std.Flags8<E>
fn std.Flags8.intersection<E>(a: std.Flags8<E>, b: std.Flags8<E>) -> std.Flags8<E>
fn std.Flags8.difference<E>(a: std.Flags8<E>, b: std.Flags8<E>) -> std.Flags8<E>
fn std.Flags8.symmetric_difference<E>(a: std.Flags8<E>, b: std.Flags8<E>) -> std.Flags8<E>
fn std.Flags8.complement<E: std.BitFlags>(f: std.Flags8<E>) -> std.Flags8<E>
fn std.Flags8.to_flags<E>(f: std.Flags8<E>) -> std.Flags<E>
impl<E> std.Default for std.Flags8<E>
struct std.Flags16<E> { .. }
fn std.Flags16.empty<E>() -> std.Flags16<E>
fn std.Flags16.of<E: std.BitFlags>(flag: E) -> std.Flags16<E>
fn std.Flags16.all<E: std.BitFlags>() -> std.Flags16<E>
fn std.Flags16.bits<E>(f: std.Flags16<E>) -> u16
fn std.Flags16.from_bits<E: std.BitFlags>(bits: u16) -> std.Option<std.Flags16<E>>
fn std.Flags16.from_bits_truncate<E: std.BitFlags>(bits: u16) -> std.Flags16<E>
fn std.Flags16.is_empty<E>(f: std.Flags16<E>) -> bool
fn std.Flags16.is_all<E: std.BitFlags>(f: std.Flags16<E>) -> bool
fn std.Flags16.count<E>(f: std.Flags16<E>) -> u64
fn std.Flags16.contains<E: std.BitFlags>(f: std.Flags16<E>, flag: E) -> bool
fn std.Flags16.contains_all<E>(f: std.Flags16<E>, other: std.Flags16<E>) -> bool
fn std.Flags16.intersects<E>(f: std.Flags16<E>, other: std.Flags16<E>) -> bool
fn std.Flags16.with<E: std.BitFlags>(f: std.Flags16<E>, flag: E) -> std.Flags16<E>
fn std.Flags16.without<E: std.BitFlags>(f: std.Flags16<E>, flag: E) -> std.Flags16<E>
fn std.Flags16.insert<E: std.BitFlags>(mut f: std.Flags16<E>, flag: E) -> bool
fn std.Flags16.remove<E: std.BitFlags>(mut f: std.Flags16<E>, flag: E) -> bool
fn std.Flags16.toggle<E: std.BitFlags>(mut f: std.Flags16<E>, flag: E) -> bool
fn std.Flags16.clear<E>(mut f: std.Flags16<E>)
fn std.Flags16.union<E>(a: std.Flags16<E>, b: std.Flags16<E>) -> std.Flags16<E>
fn std.Flags16.intersection<E>(a: std.Flags16<E>, b: std.Flags16<E>) -> std.Flags16<E>
fn std.Flags16.difference<E>(a: std.Flags16<E>, b: std.Flags16<E>) -> std.Flags16<E>
fn std.Flags16.symmetric_difference<E>(a: std.Flags16<E>, b: std.Flags16<E>) -> std.Flags16<E>
fn std.Flags16.complement<E: std.BitFlags>(f: std.Flags16<E>) -> std.Flags16<E>
fn std.Flags16.to_flags<E>(f: std.Flags16<E>) -> std.Flags<E>
impl<E> std.Default for std.Flags16<E>
struct std.Flags32<E> { .. }
fn std.Flags32.empty<E>() -> std.Flags32<E>
fn std.Flags32.of<E: std.BitFlags>(flag: E) -> std.Flags32<E>
fn std.Flags32.all<E: std.BitFlags>() -> std.Flags32<E>
fn std.Flags32.bits<E>(f: std.Flags32<E>) -> u32
fn std.Flags32.from_bits<E: std.BitFlags>(bits: u32) -> std.Option<std.Flags32<E>>
fn std.Flags32.from_bits_truncate<E: std.BitFlags>(bits: u32) -> std.Flags32<E>
fn std.Flags32.is_empty<E>(f: std.Flags32<E>) -> bool
fn std.Flags32.is_all<E: std.BitFlags>(f: std.Flags32<E>) -> bool
fn std.Flags32.count<E>(f: std.Flags32<E>) -> u64
fn std.Flags32.contains<E: std.BitFlags>(f: std.Flags32<E>, flag: E) -> bool
fn std.Flags32.contains_all<E>(f: std.Flags32<E>, other: std.Flags32<E>) -> bool
fn std.Flags32.intersects<E>(f: std.Flags32<E>, other: std.Flags32<E>) -> bool
fn std.Flags32.with<E: std.BitFlags>(f: std.Flags32<E>, flag: E) -> std.Flags32<E>
fn std.Flags32.without<E: std.BitFlags>(f: std.Flags32<E>, flag: E) -> std.Flags32<E>
fn std.Flags32.insert<E: std.BitFlags>(mut f: std.Flags32<E>, flag: E) -> bool
fn std.Flags32.remove<E: std.BitFlags>(mut f: std.Flags32<E>, flag: E) -> bool
fn std.Flags32.toggle<E: std.BitFlags>(mut f: std.Flags32<E>, flag: E) -> bool
fn std.Flags32.clear<E>(mut f: std.Flags32<E>)
fn std.Flags32.union<E>(a: std.Flags32<E>, b: std.Flags32<E>) -> std.Flags32<E>
fn std.Flags32.intersection<E>(a: std.Flags32<E>, b: std.Flags32<E>) -> std.Flags32<E>
fn std.Flags32.difference<E>(a: std.Flags32<E>, b: std.Flags32<E>) -> std.Flags32<E>
fn std.Flags32.symmetric_difference<E>(a: std.Flags32<E>, b: std.Flags32<E>) -> std.Flags32<E>
fn std.Flags32.complement<E: std.BitFlags>(f: std.Flags32<E>) -> std.Flags32<E>
fn std.Flags32.to_flags<E>(f: std.Flags32<E>) -> std.Flags<E>
impl<E> std.Default for std.Flags32<E>
struct std.BitMatrix { .. }
const std.BitMatrix.MAX_WORDS: u64 = std.BitSet.MAX_WORDS
fn std.BitMatrix.new(rows: u64, cols: u64) -> std.BitMatrix
fn std.BitMatrix.rows(m: std.BitMatrix) -> u64
fn std.BitMatrix.cols(m: std.BitMatrix) -> u64
fn std.BitMatrix.word_stride(m: std.BitMatrix) -> u64
fn std.BitMatrix.get(m: std.BitMatrix, row: u64, col: u64) -> bool
fn std.BitMatrix.set(mut m: std.BitMatrix, row: u64, col: u64) -> bool
fn std.BitMatrix.clear(mut m: std.BitMatrix, row: u64, col: u64) -> bool
fn std.BitMatrix.clear_all(mut m: std.BitMatrix)
fn std.BitMatrix.row_clear(mut m: std.BitMatrix, row: u64)
fn std.BitMatrix.row_copy(mut m: std.BitMatrix, dst: u64, src: u64)
fn std.BitMatrix.row_union_changed(mut m: std.BitMatrix, dst: u64, src: u64) -> bool
fn std.BitMatrix.row_is_empty(m: std.BitMatrix, row: u64) -> bool
fn std.BitMatrix.row_count_ones(m: std.BitMatrix, row: u64) -> u64
fn std.BitMatrix.row_for_each_set(m: std.BitMatrix, row: u64, f: u64 -> () fails E) fails E
impl std.Default for std.BitMatrix
struct std.BitSet64 { .. }
fn std.BitSet64.empty() -> std.BitSet64
fn std.BitSet64.from_bits(bits: u64) -> std.BitSet64
fn std.BitSet64.bits(s: std.BitSet64) -> u64
fn std.BitSet64.get(s: std.BitSet64, i: u64) -> bool
fn std.BitSet64.set(mut s: std.BitSet64, i: u64) -> bool
fn std.BitSet64.clear(mut s: std.BitSet64, i: u64) -> bool
fn std.BitSet64.is_empty(s: std.BitSet64) -> bool
fn std.BitSet64.count_ones(s: std.BitSet64) -> u64
fn std.BitSet64.union(a: std.BitSet64, b: std.BitSet64) -> std.BitSet64
fn std.BitSet64.intersection(a: std.BitSet64, b: std.BitSet64) -> std.BitSet64
fn std.BitSet64.difference(a: std.BitSet64, b: std.BitSet64) -> std.BitSet64
fn std.BitSet64.union_changed(mut s: std.BitSet64, other: std.BitSet64) -> bool
fn std.BitSet64.for_each_set(s: std.BitSet64, f: u64 -> () fails E) fails E
impl std.Default for std.BitSet64
struct std.BitSet128 { .. }
fn std.BitSet128.empty() -> std.BitSet128
fn std.BitSet128.from_bits(lo: u64, hi: u64) -> std.BitSet128
fn std.BitSet128.bits(s: std.BitSet128) -> (u64, u64)
fn std.BitSet128.get(s: std.BitSet128, i: u64) -> bool
fn std.BitSet128.set(mut s: std.BitSet128, i: u64) -> bool
fn std.BitSet128.clear(mut s: std.BitSet128, i: u64) -> bool
fn std.BitSet128.is_empty(s: std.BitSet128) -> bool
fn std.BitSet128.count_ones(s: std.BitSet128) -> u64
fn std.BitSet128.union(a: std.BitSet128, b: std.BitSet128) -> std.BitSet128
fn std.BitSet128.intersection(a: std.BitSet128, b: std.BitSet128) -> std.BitSet128
fn std.BitSet128.difference(a: std.BitSet128, b: std.BitSet128) -> std.BitSet128
fn std.BitSet128.union_changed(mut s: std.BitSet128, other: std.BitSet128) -> bool
fn std.BitSet128.for_each_set(s: std.BitSet128, f: u64 -> () fails E) fails E
impl std.Default for std.BitSet128
struct std.BitSet { .. }
const std.BitSet.MAX_WORDS: u64 = 16_777_216u64
const std.BitSet.MAX_BITS: u64 = 1_073_741_824u64
fn std.BitSet.new() -> std.BitSet
fn std.BitSet.with_capacity(bits: u64) -> std.BitSet
fn std.BitSet.len(s: std.BitSet) -> u64
fn std.BitSet.word_len(s: std.BitSet) -> u64
fn std.BitSet.is_empty(s: std.BitSet) -> bool
fn std.BitSet.count_ones(s: std.BitSet) -> u64
fn std.BitSet.get(s: std.BitSet, i: u64) -> bool
fn std.BitSet.set(mut s: std.BitSet, i: u64) -> bool
fn std.BitSet.clear(mut s: std.BitSet, i: u64) -> bool
fn std.BitSet.toggle(mut s: std.BitSet, i: u64) -> bool
fn std.BitSet.clear_all(mut s: std.BitSet)
fn std.BitSet.first_set(s: std.BitSet) -> std.Option<u64>
fn std.BitSet.next_set(s: std.BitSet, from: u64) -> std.Option<u64>
fn std.BitSet.last_set(s: std.BitSet) -> std.Option<u64>
fn std.BitSet.for_each_set(s: std.BitSet, f: u64 -> () fails E) fails E
fn std.BitSet.to_vec(s: std.BitSet) -> std.Vec<u64>
fn std.BitSet.union_with(mut s: std.BitSet, other: std.BitSet)
fn std.BitSet.union_changed(mut s: std.BitSet, other: std.BitSet) -> bool
fn std.BitSet.union(a: std.BitSet, b: std.BitSet) -> std.BitSet
fn std.BitSet.intersection_with(mut s: std.BitSet, other: std.BitSet)
fn std.BitSet.intersection_changed(mut s: std.BitSet, other: std.BitSet) -> bool
fn std.BitSet.intersection(a: std.BitSet, b: std.BitSet) -> std.BitSet
fn std.BitSet.difference_with(mut s: std.BitSet, other: std.BitSet)
fn std.BitSet.difference_changed(mut s: std.BitSet, other: std.BitSet) -> bool
fn std.BitSet.difference(a: std.BitSet, b: std.BitSet) -> std.BitSet
fn std.BitSet.symmetric_difference_with(mut s: std.BitSet, other: std.BitSet)
fn std.BitSet.symmetric_difference(a: std.BitSet, b: std.BitSet) -> std.BitSet
fn std.BitSet.is_subset(a: std.BitSet, b: std.BitSet) -> bool
fn std.BitSet.is_disjoint(a: std.BitSet, b: std.BitSet) -> bool
fn std.BitSet.shrink_to_fit(mut s: std.BitSet)
impl std.Eq for std.BitSet
impl std.Hash for std.BitSet
impl std.Default for std.BitSet
impl std.Show for std.BitSet
struct std.u8.Wide { hi: u8, lo: u8 }
struct std.u16.Wide { hi: u16, lo: u16 }
struct std.u32.Wide { hi: u32, lo: u32 }
struct std.u64.Wide { hi: u64, lo: u64 }
fn std.u8.mul_hi(lhs: u8, rhs: u8) -> u8 = @intrinsic("mul_hi")
fn std.u16.mul_hi(lhs: u16, rhs: u16) -> u16 = @intrinsic("mul_hi")
fn std.u32.mul_hi(lhs: u32, rhs: u32) -> u32 = @intrinsic("mul_hi")
fn std.u64.mul_hi(lhs: u64, rhs: u64) -> u64 = @intrinsic("mul_hi")
fn std.u8.mul_wide(lhs: u8, rhs: u8) -> std.u8.Wide
fn std.u16.mul_wide(lhs: u16, rhs: u16) -> std.u16.Wide
fn std.u32.mul_wide(lhs: u32, rhs: u32) -> std.u32.Wide
fn std.u64.mul_wide(lhs: u64, rhs: u64) -> std.u64.Wide
fn std.u64.div_rem_wide(w: std.u64.Wide, d: u64) -> (u64, u64) fails { std.DivByZero, std.Overflow }
fn std.u64.add_carry(a: u64, b: u64, carry: u64) -> (u64, u64)
fn std.u64.sub_borrow(a: u64, b: u64, borrow: u64) -> (u64, u64)
fn std.u8.trailing_zeros(x: u8) -> u8 = @intrinsic("trailing_zeros")
fn std.u16.trailing_zeros(x: u16) -> u16 = @intrinsic("trailing_zeros")
fn std.u32.trailing_zeros(x: u32) -> u32 = @intrinsic("trailing_zeros")
fn std.u64.trailing_zeros(x: u64) -> u64 = @intrinsic("trailing_zeros")
fn std.u8.leading_zeros(x: u8) -> u8 = @intrinsic("leading_zeros")
fn std.u16.leading_zeros(x: u16) -> u16 = @intrinsic("leading_zeros")
fn std.u32.leading_zeros(x: u32) -> u32 = @intrinsic("leading_zeros")
fn std.u64.leading_zeros(x: u64) -> u64 = @intrinsic("leading_zeros")
fn std.u8.popcount(x: u8) -> u8 = @intrinsic("popcount")
fn std.u16.popcount(x: u16) -> u16 = @intrinsic("popcount")
fn std.u32.popcount(x: u32) -> u32 = @intrinsic("popcount")
fn std.u64.popcount(x: u64) -> u64 = @intrinsic("popcount")
fn std.u8.swap_bytes(x: u8) -> u8 = @intrinsic("swap_bytes")
fn std.u16.swap_bytes(x: u16) -> u16 = @intrinsic("swap_bytes")
fn std.u32.swap_bytes(x: u32) -> u32 = @intrinsic("swap_bytes")
fn std.u64.swap_bytes(x: u64) -> u64 = @intrinsic("swap_bytes")
fn std.u8.reverse_bits(x: u8) -> u8
fn std.u16.reverse_bits(x: u16) -> u16
fn std.u32.reverse_bits(x: u32) -> u32
fn std.u64.reverse_bits(x: u64) -> u64
fn std.i8.reverse_bits(x: i8) -> i8
fn std.i16.reverse_bits(x: i16) -> i16
fn std.i32.reverse_bits(x: i32) -> i32
fn std.i64.reverse_bits(x: i64) -> i64
fn std.u8.rotate_right(x: u8, n: u8) -> u8 = @intrinsic("rotate_right")
fn std.u16.rotate_right(x: u16, n: u16) -> u16 = @intrinsic("rotate_right")
fn std.u32.rotate_right(x: u32, n: u32) -> u32 = @intrinsic("rotate_right")
fn std.u64.rotate_right(x: u64, n: u64) -> u64 = @intrinsic("rotate_right")
fn std.i8.rotate_right(x: i8, n: i8) -> i8 = @intrinsic("rotate_right")
fn std.i16.rotate_right(x: i16, n: i16) -> i16 = @intrinsic("rotate_right")
fn std.i32.rotate_right(x: i32, n: i32) -> i32 = @intrinsic("rotate_right")
fn std.i64.rotate_right(x: i64, n: i64) -> i64 = @intrinsic("rotate_right")
fn std.u8.rotate_left(x: u8, n: u8) -> u8 = @intrinsic("rotate_left")
fn std.u16.rotate_left(x: u16, n: u16) -> u16 = @intrinsic("rotate_left")
fn std.u32.rotate_left(x: u32, n: u32) -> u32 = @intrinsic("rotate_left")
fn std.u64.rotate_left(x: u64, n: u64) -> u64 = @intrinsic("rotate_left")
fn std.i8.rotate_left(x: i8, n: i8) -> i8 = @intrinsic("rotate_left")
fn std.i16.rotate_left(x: i16, n: i16) -> i16 = @intrinsic("rotate_left")
fn std.i32.rotate_left(x: i32, n: i32) -> i32 = @intrinsic("rotate_left")
fn std.i64.rotate_left(x: i64, n: i64) -> i64 = @intrinsic("rotate_left")
fn std.u64.bit(x: u64, i: u64) -> bool requires i < 64
fn std.u64.clear_lowest(x: u64) -> u64
fn std.u64.mask_below(n: u64) -> u64
fn std.u64.clmul(lhs: u64, rhs: u64) -> u64 = @intrinsic("clmul_u64")
fn std.u64.prefix_xor(x: u64) -> u64
enum std.Bound<T> { Unbounded, Included { value: T }, Excluded { value: T } }
struct std.BTreeMap<K, V> { .. }
fn std.BTreeMap.new<K, V>() -> BTreeMap<K, V>
fn std.BTreeMap.len<K, V>(m: BTreeMap<K, V>) -> u64
fn std.BTreeMap.is_empty<K, V>(m: BTreeMap<K, V>) -> bool
fn std.BTreeMap.clear<K, V>(mut m: BTreeMap<K, V>)
fn std.BTreeMap.get_view<K: std.Ord, V>(m: BTreeMap<K, V>, k: K) -> Option<view V>
fn std.BTreeMap.get_cloned<K: std.Ord, V: std.Clone>(m: BTreeMap<K, V>, k: K) -> Option<V>
fn std.BTreeMap.contains<K: std.Ord, V>(m: BTreeMap<K, V>, k: K) -> bool
fn std.BTreeMap.insert<K: std.Ord, V>(mut m: BTreeMap<K, V>, move k: K, move v: V)
fn std.BTreeMap.replace<K: std.Ord, V>(mut m: BTreeMap<K, V>, move k: K, move v: V) -> Option<V>
fn std.BTreeMap.remove<K: std.Ord, V>(mut m: BTreeMap<K, V>, k: K) -> Option<V>
fn std.BTreeMap.first_key_value_cloned<K: std.Clone, V: std.Clone>(m: BTreeMap<K, V>) -> Option<(K, V)>
fn std.BTreeMap.last_key_value_cloned<K: std.Clone, V: std.Clone>(m: BTreeMap<K, V>) -> Option<(K, V)>
fn std.BTreeMap.pop_first<K, V>(mut m: BTreeMap<K, V>) -> Option<(K, V)>
fn std.BTreeMap.pop_last<K, V>(mut m: BTreeMap<K, V>) -> Option<(K, V)>
fn std.BTreeMap.for_each<K, V>(m: BTreeMap<K, V>, f: (K, V) -> () fails E) fails E
fn std.BTreeMap.for_each_range<K: std.Ord, V>(m: BTreeMap<K, V>, lo: Bound<K>, hi: Bound<K>, f: (K, V) -> () fails E) fails E
fn std.BTreeMap.range_cloned<K: std.Ord + std.Clone, V: std.Clone>(m: BTreeMap<K, V>, lo: Bound<K>, hi: Bound<K>) -> Vec<(K, V)>
fn std.BTreeMap.keys_cloned<K: std.Clone, V>(m: BTreeMap<K, V>) -> Vec<K>
fn std.BTreeMap.entries_cloned<K: std.Clone, V: std.Clone>(m: BTreeMap<K, V>) -> Vec<(K, V)>
impl<K, V> std.Default for std.BTreeMap<K, V>
impl<K: std.Eq, V: std.Eq> std.Eq for std.BTreeMap<K, V>
impl<K: std.Show, V: std.Show> std.Show for std.BTreeMap<K, V>
struct std.BTreeSet<T> { .. }
fn std.BTreeSet.new<T>() -> BTreeSet<T>
fn std.BTreeSet.len<T>(s: BTreeSet<T>) -> u64
fn std.BTreeSet.is_empty<T>(s: BTreeSet<T>) -> bool
fn std.BTreeSet.clear<T>(mut s: BTreeSet<T>)
fn std.BTreeSet.contains<T: std.Ord>(s: BTreeSet<T>, v: T) -> bool
fn std.BTreeSet.insert<T: std.Ord>(mut s: BTreeSet<T>, move v: T) -> bool
fn std.BTreeSet.remove<T: std.Ord>(mut s: BTreeSet<T>, v: T) -> bool
fn std.BTreeSet.first_cloned<T: std.Clone>(s: BTreeSet<T>) -> Option<T>
fn std.BTreeSet.last_cloned<T: std.Clone>(s: BTreeSet<T>) -> Option<T>
fn std.BTreeSet.pop_first<T>(mut s: BTreeSet<T>) -> Option<T>
fn std.BTreeSet.pop_last<T>(mut s: BTreeSet<T>) -> Option<T>
fn std.BTreeSet.for_each<T>(s: BTreeSet<T>, f: T -> () fails E) fails E
fn std.BTreeSet.for_each_range<T: std.Ord>(s: BTreeSet<T>, lo: Bound<T>, hi: Bound<T>, f: T -> () fails E) fails E
fn std.BTreeSet.range_cloned<T: std.Ord + std.Clone>(s: BTreeSet<T>, lo: Bound<T>, hi: Bound<T>) -> Vec<T>
fn std.BTreeSet.to_vec_cloned<T: std.Clone>(s: BTreeSet<T>) -> Vec<T>
impl<T> std.Default for std.BTreeSet<T>
impl<T: std.Eq> std.Eq for std.BTreeSet<T>
impl<T: std.Show> std.Show for std.BTreeSet<T>
struct std.bytes.Span { off: u32, len: u32 }
struct std.bytes.Bytes { .. }
fn std.bytes.Bytes.new() -> std.bytes.Bytes
fn std.bytes.Bytes.with_capacity(cap: u64) -> std.bytes.Bytes
impl std.Default for std.bytes.Bytes
fn std.bytes.Bytes.zeroed(len: u64) -> std.bytes.Bytes
fn std.bytes.Bytes.len(b: std.bytes.Bytes) -> u64
fn std.bytes.Bytes.is_empty(b: std.bytes.Bytes) -> bool
fn std.bytes.Bytes.cap(b: std.bytes.Bytes) -> u64
fn std.bytes.Bytes.clear(mut b: std.bytes.Bytes)
fn std.bytes.Bytes.truncate(mut b: std.bytes.Bytes, len: u64)
fn std.bytes.Bytes.resize(mut b: std.bytes.Bytes, new_len: u64, fill: u8)
fn std.bytes.Bytes.zeroize(mut b: std.bytes.Bytes)
fn std.bytes.Bytes.truncate_zeroize(mut b: std.bytes.Bytes, len: u64)
fn std.bytes.Bytes.grow(mut b: std.bytes.Bytes, want: u64)
fn std.bytes.Bytes.reserve(mut b: std.bytes.Bytes, spare: u64)
struct std.bytes.SpareWriter { .. }
fn std.bytes.SpareWriter.written_len(w: std.bytes.SpareWriter) -> u64
fn std.bytes.SpareWriter.total_len(w: std.bytes.SpareWriter) -> u64
fn std.bytes.SpareWriter.remaining(w: std.bytes.SpareWriter) -> u64
fn std.bytes.SpareWriter.capacity(w: std.bytes.SpareWriter) -> u64
fn std.bytes.SpareWriter.push(mut w: std.bytes.SpareWriter, byte: u8)
fn std.bytes.SpareWriter.push_with(mut w: std.bytes.SpareWriter, count: u64, f: () -> u8 fails E) fails E
fn std.bytes.SpareWriter.push_bytes(mut w: std.bytes.SpareWriter, src: [u8])
fn std.bytes.SpareWriter.fill(mut w: std.bytes.SpareWriter, byte: u8, count: u64)
fn std.bytes.SpareWriter.push_xor(mut w: std.bytes.SpareWriter, a: [u8], b: [u8])
fn std.bytes.SpareWriter.copy_within(mut w: std.bytes.SpareWriter, dist: u64, count: u64)
fn std.bytes.SpareWriter.byte_at(w: std.bytes.SpareWriter, index: u64) -> u8
fn std.bytes.SpareWriter.last_byte(w: std.bytes.SpareWriter) -> u8
fn std.bytes.SpareWriter.written(w: std.bytes.SpareWriter) -> [u8]
fn std.bytes.SpareWriter.history(w: std.bytes.SpareWriter) -> [u8]
fn std.bytes.Bytes.write_spare(mut b: std.bytes.Bytes, max_add: u64, f: (mut std.bytes.SpareWriter) -> () fails E) -> u64 fails E
fn std.Vec.write_spare_u8(mut v: Vec<u8>, max_add: u64, f: (mut std.bytes.SpareWriter) -> () fails E) -> u64 fails E
fn std.bytes.Bytes.view_of(b: std.bytes.Bytes) -> [u8]
fn std.bytes.Bytes.into_buf(move b: std.bytes.Bytes) -> buf<u8>
fn std.bytes.Bytes.into_vec(move b: std.bytes.Bytes) -> Vec<u8>
fn std.bytes.Bytes.from_vec(move v: Vec<u8>) -> std.bytes.Bytes
fn std.bytes.Bytes.view_span(b: std.bytes.Bytes, s: std.bytes.Span) -> [u8]
fn std.bytes.Bytes.view_range(b: std.bytes.Bytes, from: u64, to: u64) -> [u8]
fn std.bytes.Bytes.slice_mut(mut b: std.bytes.Bytes, from: u64, to: u64) -> [u8]
fn std.bytes.Bytes.to_str(b: std.bytes.Bytes) -> str fails { std.Malformed }
fn std.bytes.Bytes.into_str(move b: std.bytes.Bytes) -> str fails { std.Malformed }
fn std.bytes.Bytes.into_str_lossy(move b: std.bytes.Bytes) -> str
fn std.bytes.Bytes.to_str_range(b: std.bytes.Bytes, from: u64, to: u64) -> str fails { std.Malformed }
fn std.bytes.Bytes.to_str_ascii(b: std.bytes.Bytes) -> str fails { std.Malformed }
fn std.bytes.Bytes.byte(b: std.bytes.Bytes, i: u64) -> u8
fn std.bytes.Bytes.set(mut b: std.bytes.Bytes, i: u64, v: u8)
fn std.bytes.Bytes.push_byte(mut b: std.bytes.Bytes, x: u8)
fn std.bytes.Bytes.push_u16_le(mut b: std.bytes.Bytes, v: u16)
fn std.bytes.Bytes.push_u24_le(mut b: std.bytes.Bytes, v: u32)
fn std.bytes.Bytes.push_u32_le(mut b: std.bytes.Bytes, v: u32)
fn std.bytes.Bytes.push_u64_le(mut b: std.bytes.Bytes, v: u64)
fn std.bytes.Bytes.put_u16_le(mut b: std.bytes.Bytes, at: u64, v: u16)
fn std.bytes.Bytes.put_u24_le(mut b: std.bytes.Bytes, at: u64, v: u32)
fn std.store_u24_le(mut data: buf<u8>, at: u64, v: u32)
fn std.bytes.Bytes.put_u32_le(mut b: std.bytes.Bytes, at: u64, v: u32)
fn std.bytes.Bytes.put_u64_le(mut b: std.bytes.Bytes, at: u64, v: u64)
fn std.bytes.Bytes.push_u16_be(mut b: std.bytes.Bytes, v: u16)
fn std.bytes.Bytes.push_u24_be(mut b: std.bytes.Bytes, v: u32)
fn std.bytes.Bytes.push_u32_be(mut b: std.bytes.Bytes, v: u32)
fn std.bytes.Bytes.push_u64_be(mut b: std.bytes.Bytes, v: u64)
fn std.bytes.Bytes.put_u16_be(mut b: std.bytes.Bytes, at: u64, v: u16)
fn std.bytes.Bytes.put_u24_be(mut b: std.bytes.Bytes, at: u64, v: u32)
fn std.store_u24_be(mut data: buf<u8>, at: u64, v: u32)
fn std.bytes.Bytes.put_u32_be(mut b: std.bytes.Bytes, at: u64, v: u32)
fn std.bytes.Bytes.put_u64_be(mut b: std.bytes.Bytes, at: u64, v: u64)
fn std.bytes.Bytes.copy_from_slice(mut b: std.bytes.Bytes, at: u64, xs: [u8], from: u64, count: u64)
fn std.bytes.Bytes.copy_from_str(mut b: std.bytes.Bytes, at: u64, s: str, from: u64, count: u64)
fn std.bytes.Bytes.copy_within(mut b: std.bytes.Bytes, dst: u64, src: u64, count: u64)
fn std.bytes.Bytes.push_str_range(mut b: std.bytes.Bytes, s: str, from: u64, count: u64)
fn std.bytes.Bytes.push_u64(mut b: std.bytes.Bytes, x: u64)
fn std.bytes.Bytes.push_i64(mut b: std.bytes.Bytes, x: i64)
fn std.bytes.Bytes.push_bytes(mut b: std.bytes.Bytes, xs: [u8])
fn std.bytes.Bytes.push_str(mut b: std.bytes.Bytes, s: str)
fn std.bytes.Bytes.push_scalar(mut b: std.bytes.Bytes, input: u32) -> u64
fn std.bytes.Bytes.push_hex(mut b: std.bytes.Bytes, x: u64, width: u64, case: std.enc.Case)
fn std.bytes.Bytes.push_hex_decoded(mut b: std.bytes.Bytes, s: str) -> u64 fails { std.Malformed }
fn std.bytes.put_byte(mut out: [u8], mut at: u64, b: u8)
fn std.bytes.next_line(src: [u8], mut at: u64) -> u64 requires at < src.len
fn std.bytes.parse_u64(src: [u8], radix: u8, mut at: u64) -> u64 fails { std.Malformed, std.Overflow } requires at <= src.len && radix >= 2 && radix <= 36
fn std.bytes.parse_i64(src: [u8], radix: u8, mut at: u64) -> i64 fails { std.Malformed, std.Overflow } requires at <= src.len && radix >= 2 && radix <= 36
fn std.bytes.each_line(src: [u8], mut out: std.bytes.Bytes, line: ([u8], mut std.bytes.Bytes) -> ())
fn std.bytes.filter_str(input: str, body: ([u8], mut std.bytes.Bytes) -> ()) -> str fails { std.Malformed }
fn std.bytes.Bytes.read_from_borrowed_fd(mut b: std.bytes.Bytes, fd: std.os.BorrowedFd, min_spare: u64) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.bytes.Bytes.read_from_fd(mut b: std.bytes.Bytes, fd: std.os.Fd, min_spare: u64) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.bytes.Bytes.read_from_borrowed_fd_upto(mut b: std.bytes.Bytes, fd: std.os.BorrowedFd, max_bytes: u64) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.bytes.Bytes.read_from_fd_upto(mut b: std.bytes.Bytes, fd: std.os.Fd, max_bytes: u64) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.bytes.Bytes.recv_from_fd(mut b: std.bytes.Bytes, fd: std.os.Fd, probe: u64) -> std.sys.DatagramInfo needs { std.os.Libc } fails { std.os.Errno }
fn std.bytes.Bytes.read_at(mut b: std.bytes.Bytes, raw: i32, at: u64, len: u64) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.bytes.Bytes.consume(mut b: std.bytes.Bytes, count: u64)
fn std.bytes.utf8_step(bytes: [u8], i: u64) -> u64 fails { std.Malformed }
fn std.bytes.utf8_rewind_incomplete(bytes: [u8], at: u64) -> u64 requires at <= bytes.len
fn std.bytes.decode_utf8_at(bytes: [u8], i: u64) -> std.text.Decoded fails { std.Malformed }
fn std.bytes.encode_utf8_at(mut dst: [u8], at: u64, cp: u32) -> u64 fails { std.Malformed }
fn std.bytes.utf8_safe_prefix_len(bytes: [u8], at: u64) -> u64
fn std.bytes.is_ascii(d: [u8]) -> bool
fn std.bytes.validate_utf8(bytes: [u8]) fails { std.Malformed }
fn std.bytes.is_valid_utf8(bytes: [u8]) -> bool
fn std.bytes.is_valid_utf8_range(bytes: [u8], from: u64, to: u64) -> bool requires from <= to && to <= bytes.len
fn std.bytes.to_str(bytes: [u8]) -> str fails { std.Malformed }
fn std.bytes.to_str_ascii(bytes: [u8]) -> str fails { std.Malformed }
fn std.bytes.load_u32_le(bytes: [u8], at: u64) -> u32 = @intrinsic("load_u32_le")
fn std.bytes.load_u64_le(bytes: [u8], at: u64) -> u64 = @intrinsic("load_u64_le")
fn std.bytes.store_u16_le(mut b: buf<u8>, at: u64, v: u16) = @intrinsic("store_u16_le")
fn std.bytes.store_u32_le(mut b: buf<u8>, at: u64, v: u32) = @intrinsic("store_u32_le")
fn std.bytes.store_u64_le(mut b: buf<u8>, at: u64, v: u64) = @intrinsic("store_u64_le")
fn std.bytes.store_u16_be(mut b: buf<u8>, at: u64, v: u16)
fn std.bytes.store_u32_be(mut b: buf<u8>, at: u64, v: u32)
fn std.bytes.store_u64_be(mut b: buf<u8>, at: u64, v: u64)
fn std.bytes.load_u16_le(bytes: [u8], at: u64) -> u16
fn std.bytes.load_u16_be(bytes: [u8], at: u64) -> u16
fn std.bytes.load_u24_le(bytes: [u8], at: u64) -> u32
fn std.bytes.load_u24_be(bytes: [u8], at: u64) -> u32
fn std.bytes.load_u32_be(bytes: [u8], at: u64) -> u32
fn std.bytes.load_u64_be(bytes: [u8], at: u64) -> u64
fn std.bytes.load_i16_le(bytes: [u8], at: u64) -> i16
fn std.bytes.load_i16_be(bytes: [u8], at: u64) -> i16
fn std.bytes.load_i24_le(bytes: [u8], at: u64) -> i32
fn std.bytes.load_i24_be(bytes: [u8], at: u64) -> i32
fn std.bytes.load_i32_le(bytes: [u8], at: u64) -> i32
fn std.bytes.load_i32_be(bytes: [u8], at: u64) -> i32
fn std.bytes.load_i64_le(bytes: [u8], at: u64) -> i64
fn std.bytes.load_i64_be(bytes: [u8], at: u64) -> i64
fn std.bytes.eq(a: [u8], b: [u8]) -> bool
fn std.bytes.starts_with(d: [u8], prefix: [u8]) -> bool
fn std.bytes.ends_with(d: [u8], suffix: [u8]) -> bool
fn std.bytes.rfind_byte(d: [u8], c: u8) -> Option<u64>
fn std.bytes.rfind(d: [u8], needle: [u8]) -> Option<u64>
fn std.bytes.is_space(c: u8) -> bool
fn std.bytes.trim_ascii_start(d: [u8]) -> [u8] from { d }
fn std.bytes.trim_ascii_end(d: [u8]) -> [u8] from { d }
fn std.bytes.trim_ascii(d: [u8]) -> [u8] from { d }
fn std.bytes.count_byte(d: [u8], c: u8) -> u64
fn std.Vec.zeroed_u8(n: u64) -> Vec<u8>
fn std.Vec.grow_u8(mut v: Vec<u8>, want: u64)
fn std.Vec.resize_u8(mut v: Vec<u8>, new_len: u64, fill: u8)
fn std.Vec.zeroize(mut v: Vec<u8>)
fn std.Vec.truncate_zeroize(mut v: Vec<u8>, new_len: u64)
fn std.Vec.into_buf(move v: Vec<u8>) -> buf<u8>
fn std.Vec.view_span(v: Vec<u8>, s: std.bytes.Span) -> [u8]
fn std.Vec.view_range(v: Vec<u8>, from: u64, to: u64) -> [u8]
fn std.Vec.byte(v: Vec<u8>, i: u64) -> u8
fn std.bytes.set_byte(mut v: Vec<u8>, i: u64, b: u8)
fn std.Vec.to_str(v: Vec<u8>) -> str fails { std.Malformed }
fn std.Vec.into_str(move v: Vec<u8>) -> str fails { std.Malformed }
fn std.Vec.to_str_range(v: Vec<u8>, from: u64, to: u64) -> str fails { std.Malformed }
fn std.Vec.to_str_ascii(v: Vec<u8>) -> str fails { std.Malformed }
fn std.Vec.push_byte(mut v: Vec<u8>, x: u8)
fn std.Vec.push_u16_le(mut v: Vec<u8>, x: u16)
fn std.Vec.push_u24_le(mut v: Vec<u8>, x: u32)
fn std.Vec.push_u32_le(mut v: Vec<u8>, x: u32)
fn std.Vec.push_u64_le(mut v: Vec<u8>, x: u64)
fn std.Vec.put_u16_le(mut v: Vec<u8>, at: u64, x: u16)
fn std.Vec.put_u24_le(mut v: Vec<u8>, at: u64, x: u32)
fn std.Vec.put_u32_le(mut v: Vec<u8>, at: u64, x: u32)
fn std.Vec.put_u64_le(mut v: Vec<u8>, at: u64, x: u64)
fn std.Vec.push_u16_be(mut v: Vec<u8>, x: u16)
fn std.Vec.push_u24_be(mut v: Vec<u8>, x: u32)
fn std.Vec.push_u32_be(mut v: Vec<u8>, x: u32)
fn std.Vec.push_u64_be(mut v: Vec<u8>, x: u64)
fn std.Vec.put_u16_be(mut v: Vec<u8>, at: u64, x: u16)
fn std.Vec.put_u24_be(mut v: Vec<u8>, at: u64, x: u32)
fn std.Vec.put_u32_be(mut v: Vec<u8>, at: u64, x: u32)
fn std.Vec.put_u64_be(mut v: Vec<u8>, at: u64, x: u64)
fn std.Vec.copy_from_slice(mut v: Vec<u8>, at: u64, xs: [u8], from: u64, count: u64)
fn std.Vec.copy_from_str(mut v: Vec<u8>, at: u64, s: str, from: u64, count: u64)
fn std.Vec.push_str(mut v: Vec<u8>, s: str)
fn std.Vec.push_str_range(mut v: Vec<u8>, s: str, from: u64, count: u64)
fn std.Vec.push_u64(mut v: Vec<u8>, x: u64)
fn std.Vec.push_i64(mut v: Vec<u8>, x: i64)
fn std.Vec.push_scalar(mut v: Vec<u8>, input: u32) -> u64
fn std.Vec.push_hex(mut v: Vec<u8>, x: u64, width: u64, case: std.enc.Case)
fn std.Vec.push_hex_decoded(mut v: Vec<u8>, s: str) -> u64 fails { std.Malformed }
fn std.Vec.consume(mut v: Vec<u8>, count: u64)
fn std.Vec.read_from_borrowed_fd(mut v: Vec<u8>, fd: std.os.BorrowedFd, min_spare: u64) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.Vec.read_from_fd(mut v: Vec<u8>, fd: std.os.Fd, min_spare: u64) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.Vec.read_from_borrowed_fd_upto(mut v: Vec<u8>, fd: std.os.BorrowedFd, max_bytes: u64) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.Vec.read_from_fd_upto(mut v: Vec<u8>, fd: std.os.Fd, max_bytes: u64) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.Vec.recv_from_fd(mut v: Vec<u8>, fd: std.os.Fd, probe: u64) -> std.sys.DatagramInfo needs { std.os.Libc } fails { std.os.Errno }
fn std.Vec.read_at(mut v: Vec<u8>, raw: i32, at: u64, len: u64) -> u64 needs { std.os.Libc } fails { std.os.Errno }
struct std.bytes.Reader { .. }
fn std.bytes.Reader.new(bytes: [u8]) -> std.bytes.Reader
fn std.bytes.Reader.pos(r: std.bytes.Reader) -> u64
fn std.bytes.Reader.remaining(r: std.bytes.Reader) -> u64
fn std.bytes.Reader.is_empty(r: std.bytes.Reader) -> bool
fn std.bytes.Reader.view_of(r: std.bytes.Reader) -> [u8]
fn std.bytes.Reader.peek_u8(r: std.bytes.Reader) -> Option<u8>
fn std.bytes.Reader.u8(mut r: std.bytes.Reader) -> Option<u8>
fn std.bytes.Reader.u16_le(mut r: std.bytes.Reader) -> Option<u16>
fn std.bytes.Reader.u16_be(mut r: std.bytes.Reader) -> Option<u16>
fn std.bytes.Reader.u32_le(mut r: std.bytes.Reader) -> Option<u32>
fn std.bytes.Reader.u32_be(mut r: std.bytes.Reader) -> Option<u32>
fn std.bytes.Reader.u64_le(mut r: std.bytes.Reader) -> Option<u64>
fn std.bytes.Reader.u64_be(mut r: std.bytes.Reader) -> Option<u64>
fn std.bytes.Reader.bool(mut r: std.bytes.Reader) -> Option<bool>
fn std.bytes.Reader.i8(mut r: std.bytes.Reader) -> Option<i8>
fn std.bytes.Reader.i16_le(mut r: std.bytes.Reader) -> Option<i16>
fn std.bytes.Reader.i16_be(mut r: std.bytes.Reader) -> Option<i16>
fn std.bytes.Reader.i32_le(mut r: std.bytes.Reader) -> Option<i32>
fn std.bytes.Reader.i32_be(mut r: std.bytes.Reader) -> Option<i32>
fn std.bytes.Reader.i64_le(mut r: std.bytes.Reader) -> Option<i64>
fn std.bytes.Reader.i64_be(mut r: std.bytes.Reader) -> Option<i64>
fn std.bytes.Reader.take(mut r: std.bytes.Reader, n: u64) -> Option<[u8]>
fn std.bytes.Reader.skip(mut r: std.bytes.Reader, n: u64) -> Option<()>
fn std.bytes.Reader.seek(mut r: std.bytes.Reader, at: u64) -> Option<()>
struct std.bytes.Writer { .. }
fn std.bytes.Writer.new() -> std.bytes.Writer
fn std.bytes.Writer.with_capacity(cap: u64) -> std.bytes.Writer
impl std.Default for std.bytes.Writer
impl std.Eq for std.bytes.Writer
fn std.bytes.Writer.len(w: std.bytes.Writer) -> u64
fn std.bytes.Writer.is_empty(w: std.bytes.Writer) -> bool
fn std.bytes.Writer.view_of(w: std.bytes.Writer) -> [u8]
fn std.bytes.Writer.into_vec(move w: std.bytes.Writer) -> Vec<u8>
fn std.bytes.Writer.push_u8(mut w: std.bytes.Writer, v: u8)
fn std.bytes.Writer.push_u16_le(mut w: std.bytes.Writer, v: u16)
fn std.bytes.Writer.push_u16_be(mut w: std.bytes.Writer, v: u16)
fn std.bytes.Writer.push_u32_le(mut w: std.bytes.Writer, v: u32)
fn std.bytes.Writer.push_u32_be(mut w: std.bytes.Writer, v: u32)
fn std.bytes.Writer.push_u64_le(mut w: std.bytes.Writer, v: u64)
fn std.bytes.Writer.push_u64_be(mut w: std.bytes.Writer, v: u64)
fn std.bytes.Writer.put_u8(mut w: std.bytes.Writer, at: u64, v: u8)
fn std.bytes.Writer.put_u16_le(mut w: std.bytes.Writer, at: u64, v: u16)
fn std.bytes.Writer.put_u16_be(mut w: std.bytes.Writer, at: u64, v: u16)
fn std.bytes.Writer.put_u32_le(mut w: std.bytes.Writer, at: u64, v: u32)
fn std.bytes.Writer.put_u32_be(mut w: std.bytes.Writer, at: u64, v: u32)
fn std.bytes.Writer.put_u64_le(mut w: std.bytes.Writer, at: u64, v: u64)
fn std.bytes.Writer.put_u64_be(mut w: std.bytes.Writer, at: u64, v: u64)
fn std.bytes.Writer.put_bytes(mut w: std.bytes.Writer, at: u64, xs: [u8])
fn std.bytes.Writer.push_bytes(mut w: std.bytes.Writer, xs: [u8])
fn std.bytes.Writer.resize(mut w: std.bytes.Writer, new_len: u64, fill: u8)
fn std.bytes.Writer.push_hex(mut w: std.bytes.Writer, x: u64, width: u64, case: std.enc.Case)
fn std.bytes.store_u16_le_slice(mut dst: [u8], at: u64, v: u16) = @intrinsic("store_u16_le")
fn std.bytes.store_u32_le_slice(mut dst: [u8], at: u64, v: u32) = @intrinsic("store_u32_le")
fn std.bytes.store_u64_le_slice(mut dst: [u8], at: u64, v: u64) = @intrinsic("store_u64_le")
fn std.bytes.store_u16_be_slice(mut dst: [u8], at: u64, v: u16)
fn std.bytes.store_u32_be_slice(mut dst: [u8], at: u64, v: u32)
fn std.bytes.store_u64_be_slice(mut dst: [u8], at: u64, v: u64)
fn std.bytes.mask64(d: [u8], at: u64, c: u8) -> u64 requires at <= d.len && d.len - at >= 64
fn std.bytes.mask64_3(d: [u8], at: u64, a: u8, b: u8, c: u8) -> u64 requires at <= d.len && d.len - at >= 64
fn std.bytes.mask64_2(d: [u8], at: u64, a: u8, b: u8) -> u64 requires at <= d.len && d.len - at >= 64
fn std.bytes.mask64_4(d: [u8], at: u64, a: u8, b: u8, c: u8, e: u8) -> u64 requires at <= d.len && d.len - at >= 64
fn std.bytes.find_non_ascii(d: [u8], from: u64, to: u64) -> u64 requires from <= to && to <= d.len ensures { r => r >= from && r <= to }
fn std.bytes.repeat_lut16_to_32(t: [u8; 16]) -> [u8; 32]
fn std.bytes.repeat_lut16_to_64(t: [u8; 16]) -> [u8; 64]
fn std.bytes.find_stop_nibble(d: [u8], from: u64, to: u64, lo: [u8; 16], hi: [u8; 16]) -> u64 requires from <= to && to <= d.len ensures { r => r >= from && r <= to }
fn std.bytes.find_stop_nibble_not(d: [u8], from: u64, to: u64, lo: [u8; 16], hi: [u8; 16]) -> u64 requires from <= to && to <= d.len ensures { r => r >= from && r <= to }
fn std.bytes.find_stop_nibble_or2(d: [u8], from: u64, to: u64, lo: [u8; 16], hi: [u8; 16], a: u8, b: u8) -> u64 requires from <= to && to <= d.len ensures { r => r >= from && r <= to }
struct std.bytes.Hits { c: u8, base: u64, mask: u64, ahead: u64 }
fn std.bytes.hits(c: u8, from: u64) -> std.bytes.Hits
fn std.bytes.Hits.next(mut h: std.bytes.Hits, d: [u8]) -> Option<u64>
fn std.bytes.eq_ignore_ascii_case(bytes: [u8], from: u64, to: u64, lit: str) -> bool requires from <= to && to <= bytes.len
fn std.bytes.find_byte_opt(haystack: [u8], needle: u8) -> Option<u64>
fn std.bytes.find_any2(haystack: [u8], a: u8, b: u8) -> Option<u64>
fn std.bytes.common_prefix_len(a: [u8], b: [u8]) -> u64
fn std.bytes.cmp(a: [u8], b: [u8]) -> Ordering
fn std.bytes.find_byte(buf: [u8], from: u64, to: u64, needle: u8) -> u64 requires from <= to && to <= buf.len ensures { r => r >= from && r <= to }
fn std.bytes.find_byte2(buf: [u8], from: u64, to: u64, a: u8, b: u8) -> u64 requires from <= to && to <= buf.len ensures { r => r >= from && r <= to }
fn std.bytes.find_byte3(buf: [u8], from: u64, to: u64, a: u8, b: u8, c: u8) -> u64 requires from <= to && to <= buf.len ensures { r => r >= from && r <= to }
fn std.bytes.find(buf: [u8], from: u64, to: u64, needle: [u8]) -> u64 requires from <= to && to <= buf.len ensures { r => r >= from && r <= to }
fn std.bytes.find_pair_offsets(needle: [u8]) -> (u64, u64) requires needle.len >= 2
fn std.bytes.of_str(s: str) -> Vec<u8>
enum std.bytes.ByteSetMode { Empty, Single, Dual, NibbleLut, Bitmap }
struct std.bytes.ByteSet { .. }
impl std.Eq for std.bytes.ByteSet
fn std.bytes.ByteSet.mode(set: std.bytes.ByteSet) -> std.bytes.ByteSetMode
fn std.bytes.ByteSet.bitmap(set: std.bytes.ByteSet) -> [u64; 4]
fn std.bytes.ByteSet.nibble_luts(set: std.bytes.ByteSet) -> ([u8; 16], [u8; 16])
fn std.bytes.ByteSet.from_bitmap(bitmap: [u64; 4]) -> std.bytes.ByteSet
fn std.bytes.ByteSet.new() -> std.bytes.ByteSet
fn std.bytes.ByteSet.of(bytes: [u8]) -> std.bytes.ByteSet
fn std.bytes.ByteSet.range(lo: u8, hi: u8) -> std.bytes.ByteSet
fn std.bytes.ByteSet.union(a: std.bytes.ByteSet, b: std.bytes.ByteSet) -> std.bytes.ByteSet
fn std.bytes.ByteSet.ascii_ctrl_or(extra: [u8]) -> std.bytes.ByteSet
fn std.bytes.ByteSet.contains(set: std.bytes.ByteSet, b: u8) -> bool
fn std.bytes.ByteSet.find_first(set: std.bytes.ByteSet, data: [u8], from: u64) -> Option<u64>
fn std.bytes.ByteSet.find_first_not(set: std.bytes.ByteSet, data: [u8], from: u64) -> Option<u64>
fn std.bytes.ByteSet.contains_any(set: std.bytes.ByteSet, data: [u8]) -> bool
enum cli.Shell { Bash, Zsh, Fish }
fn cli.complete(s: cli.Spec, shell: cli.Shell) -> str
enum cli.ParseError { UnknownFlag { cmd: cli.CmdId, flag: str, suggestion: Option<str> = .None, pass_through_tip: bool = false, }, UnknownSubcommand { cmd: cli.CmdId, name: str, suggestion: Option<str> = .None, }, UnexpectedArgument { cmd: cli.CmdId, token: str, }, UnexpectedValue { cmd: cli.CmdId, arg: Option<cli.ArgId> = .None, flag: str, value: str, }, MissingValue { cmd: cli.CmdId, arg: Option<cli.ArgId> = .None, flag: str, need: u8 = 1, got: u8 = 0, }, InvalidValue { cmd: cli.CmdId, arg: cli.ArgId, flag: str, raw: str, expected: str, detail: str = "", }, Duplicate { cmd: cli.CmdId, arg: cli.ArgId, flag: str, }, MissingRequired { cmd: cli.CmdId, args: Vec<cli.ArgId>, }, MissingSubcommand { cmd: cli.CmdId, }, Conflict { cmd: cli.CmdId, first: cli.ArgId, first_flag: str, second: cli.ArgId, second_flag: str, }, MissingDependency { cmd: cli.CmdId, arg: cli.ArgId, flag: str, required: cli.ArgId, }, Custom { cmd: cli.CmdId, message: str, } }
enum cli.ErrorStyle { Clap, Compact { prefix: str, }, Json }
fn cli.ParseError.cmd(err: cli.ParseError) -> cli.CmdId
fn cli.render_error(s: cli.Spec, err: cli.ParseError, style: cli.ErrorStyle) -> str
enum cli.HelpLevel { Short, Long, All }
fn cli.help(s: cli.Spec, cmd: cli.CmdId, level: cli.HelpLevel) -> str
fn cli.internal.derive_command(s: std.meta.Schema) -> std.meta.DerivePlan
fn cli.internal.derive_value(s: std.meta.Schema) -> std.meta.DerivePlan
struct cli.internal.CommandAttrs { name: str = "", about: str = "", version: str = "", after_help: str = "", positional: bool = false, root: bool = false, flag: bool = false, count: bool = false, last_wins: bool = false, exclusive: bool = false, arity: u8 = 1, default_missing: str = "", delimiter: str = "", short: str = "", long: str = "", alias: str = "", negatable: bool = false, negate: str = "", negate_help: str = "", expand: str = "", allow_hyphen_values: bool = false, allow_non_letter_hyphens: bool = false, trailing_var_arg: bool = false, prescan: bool = false, early_exit: bool = false, env: str = "", require: str = "", conflicts: str = "", section: str = "", help: str = "", default: str = "", value_name: str = "", hidden: bool = false, short_help: bool = true, complete: str = "" }
struct cli.internal.ValueAttrs { name: str = "", alias: str = "", case_insensitive: bool = false, hidden: bool = false }
fn cli.internal.first_line(text: str) -> str
fn cli.internal.is_exact_alias(alias: str) -> bool
fn cli.internal.kebab_name(name: str) -> str
fn cli.internal.last(texts: Vec<str>) -> str
fn cli.internal.arg_arity(a: cli.Arg) -> u64
fn cli.internal.count_positions_of(m: cli.Matches, arg: cli.ArgId) -> u64
fn cli.internal.count_active_of(m: cli.Matches, arg: cli.ArgId) -> u64
fn cli.internal.collect_active<T>(m: cli.Matches, cmd: cli.CmdId, field: str, use_fb: bool, push_hit: (u64, mut Vec<T>) -> (), fb: (move str) -> Option<T>,) -> Vec<T>
fn cli.internal.env_fallback_index(a: cli.Arg, env_vals: Vec<cli.EnvVal>) -> Option<u64>
fn cli.internal.os_paths(m: cli.Matches, cmd: cli.CmdId, field: str) -> Vec<std.path.OsPath>
fn cli.internal.os_path(m: cli.Matches, cmd: cli.CmdId, field: str) -> Option<std.path.OsPath>
fn cli.internal.os_path_one(m: cli.Matches, cmd: cli.CmdId, field: str) -> std.path.OsPath
fn cli.internal.os_path_pairs(m: cli.Matches, cmd: cli.CmdId, field: str) -> Vec<(str, std.path.OsPath)>
fn cli.internal.os_path_pair(m: cli.Matches, cmd: cli.CmdId, field: str) -> Option<(str, std.path.OsPath)>
fn cli.internal.os_path_pair_one(m: cli.Matches, cmd: cli.CmdId, field: str) -> (str, std.path.OsPath)
fn cli.internal.raw_operands(m: cli.Matches, cmd: cli.CmdId, field: str) -> Vec<cli.RawOperand>
fn cli.internal.raw_operand(m: cli.Matches, cmd: cli.CmdId, field: str) -> Option<cli.RawOperand>
fn cli.internal.raw_operand_one(m: cli.Matches, cmd: cli.CmdId, field: str) -> cli.RawOperand
fn cli.internal.groups(m: cli.Matches, cmd: cli.CmdId, field: str) -> Vec<Vec<str>>
fn cli.internal.group(m: cli.Matches, cmd: cli.CmdId, field: str) -> Option<Vec<str>>
fn cli.internal.pairs(m: cli.Matches, cmd: cli.CmdId, field: str) -> Vec<(str, str)>
fn cli.internal.pair(m: cli.Matches, cmd: cli.CmdId, field: str) -> Option<(str, str)>
fn cli.internal.pair_one(m: cli.Matches, cmd: cli.CmdId, field: str) -> (str, str)
fn cli.internal.count_u8(m: cli.Matches, cmd: cli.CmdId, field: str) -> u8
fn cli.internal.count_u16(m: cli.Matches, cmd: cli.CmdId, field: str) -> u16
fn cli.internal.count_u32(m: cli.Matches, cmd: cli.CmdId, field: str) -> u32
fn cli.internal.cmd_name(m: cli.Matches, cmd: cli.CmdId) -> str
fn cli.internal.is_default_cmd(m: cli.Matches, cmd: cli.CmdId) -> bool
struct cli.Header { name: str, about: str = "", version: str = "", after_help: str = "" }
struct cli.CmdId { .. }
struct cli.ArgId { .. }
const cli.ROOT_CMD: cli.CmdId = cli.CmdId { id: 0 }
struct cli.ArgOptions { default_missing: str = "", delimiter: str = "", negate: Vec<str> = [], expand: Vec<str> = [], allow_hyphen_values: bool = false, allow_non_letter_hyphens: bool = false, trailing_var_arg: bool = false, prescan: bool = false, early_exit: bool = false, require: Vec<str> = [], conflicts: Vec<str> = [], env: str = "", raw_bytes: bool = false, raw_pair_value: bool = false }
enum cli.ArgRole { Option { short: str = "", long: str = "", aliases: Vec<str> = [], last_wins: bool = false, arity: u8 = 1, value_name: str = "", default: Option<str> = .None, }, Flag { short: str = "", long: str = "", aliases: Vec<str> = [], negatable: bool = false, default: Option<str> = .None, }, Count { short: str = "", long: str = "", aliases: Vec<str> = [], }, Positional { value_name: str = "", default: Option<str> = .None, } }
struct cli.Attrs { role: cli.ArgRole = cli.ArgRole.Option {}, help: str = "", opts: cli.ArgOptions = cli.ArgOptions {}, section: str = "", hidden: bool = false, short_help: bool = true, complete: str = "", choices: Vec<str> = [] }
enum cli.Kind { Flag, Toggle, One, Maybe, Many }
struct cli.RawOperand { path: std.path.OsPath, after_double_dash: bool = false }
fn cli.RawOperand.is_stdin(op: cli.RawOperand) -> bool
struct cli.ValueError { text: str, expected: str = "", detail: str = "" }
trait cli.Value
fn cli.Value.kind() -> cli.Kind
fn cli.Value.read(move texts: Vec<str>) -> Self fails { cli.ValueError }
fn cli.Value.choices() -> Vec<str>
enum cli.UsageKind { Help { level: cli.HelpLevel = cli.HelpLevel.Short }, Version, Completion { shell: cli.Shell = cli.Shell.Bash }, Error { err: cli.ParseError } }
struct cli.Usage { message: str, usage: str, code: u8, kind: cli.UsageKind }
fn cli.refuse(move message: str) -> cli.Usage
trait cli.Command
fn cli.Command.header() -> cli.Header
fn cli.Command.spec(mut s: cli.Spec, cmd: cli.CmdId)
fn cli.Command.decode(m: cli.Matches, cmd: cli.CmdId) -> Self from {} fails { cli.Usage }
fn cli.read_u64(text: str) -> u64 fails { cli.ValueError }
impl cli.Value for bool
impl cli.Value for str
impl cli.Value for u64
impl cli.Value for u32
impl cli.Value for u16
impl cli.Value for u8
impl cli.Value for i64
impl cli.Value for i32
impl cli.Value for i16
impl cli.Value for i8
impl cli.Value for f64
impl cli.Value for f32
impl cli.Value for std.bytes.Bytes
impl cli.Value for std.path.OsPath
impl cli.Value for std.sys.ColorMode
impl cli.Value for cli.RawOperand
impl<T: cli.Value> cli.Value for Option<T>
impl<T: cli.Value> cli.Value for Vec<T>
impl<A: cli.Value, B: cli.Value> cli.Value for (A, B)
struct cli.Toggle { on: bool }
impl cli.Value for cli.Toggle
struct cli.Utf8Error { index: u64, at: u64, byte: u8 }
fn cli.Utf8Error.message(e: cli.Utf8Error) -> str
fn cli.decode_words(raw: [std.bytes.Bytes]) -> Vec<str> fails { cli.Utf8Error }
fn cli.texts(m: cli.Matches, cmd: cli.CmdId, field: str) -> Vec<str>
fn cli.hit_arg_nos(m: cli.Matches, cmd: cli.CmdId, field: str) -> Vec<u64>
fn cli.positional_after_dd(m: cli.Matches, index: u64) -> bool
fn cli.count_hits(m: cli.Matches, cmd: cli.CmdId, field: str) -> u64
fn cli.last_of(m: cli.Matches, cmd: cli.CmdId, fields: Vec<str>) -> Option<str>
fn cli.chosen(m: cli.Matches, cmd: cli.CmdId) -> cli.CmdId
fn cli.conflicts_of(m: cli.Matches, cmd: cli.CmdId, move fields: Vec<str>) -> cli.Usage
fn cli.invalid(m: cli.Matches, cmd: cli.CmdId, field: str, text: str, expected: str, detail: str) -> cli.Usage
fn cli.parse<T: cli.Command>(args: Vec<str>) -> T fails { cli.Usage }
fn cli.parse_versioned<T: cli.Command>(name: str, version: str, args: Vec<str>) -> T fails { cli.Usage }
fn cli.parse_spec<T: cli.Command>(move s: cli.Spec, args: [str]) -> T fails { cli.Usage }
fn cli.parse_bytes<T: cli.Command>(args: [std.bytes.Bytes]) -> T fails { cli.Usage }
fn cli.parse_versioned_bytes<T: cli.Command>(name: str, version: str, args: [std.bytes.Bytes]) -> T fails { cli.Usage }
fn cli.match_env_bytes(move spec: cli.Spec) -> cli.Matches needs { std.sys.Env } fails { cli.Usage }
fn cli.try_parse_env_as<T: cli.Command>(name: str, version: str) -> T needs { std.sys.Env } fails { cli.Usage }
fn cli.parse_self<T: cli.Command>() -> T needs { std.sys.Env, std.sys.Process } fails { cli.Usage }
fn cli.run<T: cli.Command>(body: T -> u8 fails E) -> u8 needs { std.sys.Env, std.sys.Process, std.sys.Stdio } fails E
fn cli.run_as<T: cli.Command>(name: str, version: str, body: T -> u8 fails E) -> u8 needs { std.sys.Env, std.sys.Stdio } fails E
fn cli.report(move u: cli.Usage) -> u8 needs { std.sys.Stdio }
fn cli.show(move u: cli.Usage) -> str
fn cli.prescan(s: cli.Spec, args: [str]) -> Vec<cli.Hit>
fn cli.matches(move s: cli.Spec, args: Vec<str>) -> cli.Matches fails { cli.Usage }
fn cli.matches_bytes_target(move spec: cli.Spec, args: [std.bytes.Bytes], os: u8) -> cli.Matches fails { cli.Usage }
fn cli.matches_bytes(move s: cli.Spec, args: [std.bytes.Bytes]) -> cli.Matches fails { cli.Usage }
fn cli.Spec.find_option(s: cli.Spec, cmd: cli.CmdId, spelling: str) -> Option<cli.ArgId>
fn cli.next_value_words_bytes(s: cli.Spec, token: [u8]) -> u64
struct cli.Cmd { name: str, hidden: bool = false, .. }
struct cli.Arg { field: str, .. }
struct cli.Spec { cmds: Vec<cli.Cmd>, args: Vec<cli.Arg>, version: str = "", usage_lines: Vec<str> = [], wrap: u64 = 100, error_style: cli.ErrorStyle = cli.ErrorStyle.Clap, .. }
struct cli.Hit { arg: cli.ArgId, text: Option<str>, after_double_dash: bool = false, arg_no: u64 = 0, .. }
fn cli.Hit.os_path(h: Hit) -> std.path.OsPath
struct cli.EnvVal { name: str, value: str }
struct cli.Matches { spec: cli.Spec, hits: Vec<cli.Hit>, env_vals: Vec<cli.EnvVal> = [], .. }
fn cli.root(move name: str, move help: str) -> cli.Spec
fn cli.with_version(move s: cli.Spec, version: str) -> cli.Spec
fn cli.with_after_help(move s: cli.Spec, text: str) -> cli.Spec
fn cli.with_usage_lines(move s: cli.Spec, move lines: Vec<str>) -> cli.Spec
fn cli.with_wrap(move s: cli.Spec, width: u64) -> cli.Spec
fn cli.with_error_style(move s: cli.Spec, move style: cli.ErrorStyle) -> cli.Spec
fn cli.describe<T: cli.Command>(name: str) -> cli.Spec
fn cli.arg(mut s: cli.Spec, cmd: cli.CmdId, move field: str, kind: cli.Kind, move a: cli.Attrs) -> cli.ArgId
fn cli.sub(mut s: cli.Spec, parent: cli.CmdId, move name: str, move help: str) -> cli.CmdId
fn cli.hide(mut s: cli.Spec, cmd: cli.CmdId)
fn cli.sub_aliased(mut s: cli.Spec, parent: cli.CmdId, move name: str, move aliases: Vec<str>, move help: str) -> cli.CmdId
fn cli.default_sub(mut s: cli.Spec, parent: cli.CmdId, move help: str) -> cli.CmdId
fn cli.Spec.find_child(s: cli.Spec, cmd: cli.CmdId, name: str) -> Option<cli.CmdId>
fn cli.Spec.find_arg(s: cli.Spec, cmd: cli.CmdId, field: str) -> Option<cli.ArgId>
fn cli.Spec.field(s: cli.Spec, arg: cli.ArgId) -> view str
fn cli.Spec.command_name(s: cli.Spec, cmd: cli.CmdId) -> view str
fn cli.usage(s: cli.Spec, cmd: cli.CmdId) -> str
fn cli.testing.raw_arg(prefix: str, tail: [u8]) -> std.bytes.Bytes
fn cli.testing.bad_utf8(arg: u64, at: u64, byte: u8) -> str
fn cli.testing.bad_utf8_prefixed(name: str, arg: u64, at: u64, byte: u8) -> str
fn cli.testing.bad_utf8_line_prefixed(name: str, arg: u64, at: u64, byte: u8) -> str
fn cli.testing.assert_bad_utf8_named(msg: str, arg: u64) needs { std.test.Asserts }
fn cli.testing.seed_sibling(raw_path: std.bytes.Bytes, raw_body: [u8], fffd_path: str, fffd_body: [u8]) needs { std.sys.Fs } fails { std.sys.IoError }
const std.compress.deflate.DEFAULT_MAX_OUT: u64 = 67_108_864
const std.compress.deflate.DEFAULT_MAX_BLOCKS: u64 = 1_000_000
const std.compress.deflate.WINDOW: u64 = 32_768
const std.compress.deflate.BLOCK: u64 = 32_768
const std.compress.deflate.CHAIN: u64 = 96
enum std.compress.deflate.Error { Malformed, Truncated, OutputTooLarge, ChecksumMismatch, BlockLimit, UnsupportedDictionary }
struct std.compress.deflate.Options { max_out: u64 = DEFAULT_MAX_OUT, max_blocks: u64 = DEFAULT_MAX_BLOCKS, size_hint: u64 = 0 }
fn std.compress.deflate.Options.default() -> Options
struct std.compress.deflate.Inflated { bytes: Vec<u8>, consumed: u64 }
struct std.compress.deflate.Bits { at: u64, buffer: u64, count: u64 }
fn std.compress.deflate.inflate_prefix_with_scratch_into(input: [u8], options: Options, max_window: u64, mut scratch: InflateScratch, mut out: Vec<u8>,) -> InflatePrefix fails { Error }
fn std.compress.deflate.inflate_prefix_into(input: [u8], options: Options, max_window: u64, mut out: Vec<u8>,) -> InflatePrefix fails { Error }
fn std.compress.deflate.inflate_consumed_with_scratch_into(input: [u8], options: Options, max_window: u64, mut scratch: InflateScratch, mut out: Vec<u8>,) -> InflatedInto fails { Error }
fn std.compress.deflate.inflate_consumed_into(input: [u8], options: Options, max_window: u64, mut out: Vec<u8>) -> InflatedInto fails { Error }
fn std.compress.deflate.inflate_consumed(input: [u8], options: Options, max_window: u64) -> Inflated fails { Error }
fn std.compress.deflate.inflate_with_scratch_into(input: [u8], options: Options, mut scratch: InflateScratch, mut out: Vec<u8>,) -> u64 fails { Error }
fn std.compress.deflate.inflate_into(input: [u8], options: Options, mut out: Vec<u8>) -> u64 fails { Error }
fn std.compress.deflate.inflate(input: [u8], options: Options) -> Vec<u8> fails { Error }
fn std.compress.deflate.inflate_raw(input: [u8], max_out: u64) -> Vec<u8> fails { Error }
fn std.compress.deflate.adler32(bytes: [u8]) -> u32
fn std.compress.deflate.adler32_from(adler: u32, bytes: [u8]) -> u32
fn std.compress.deflate.inflate_zlib_consumed_with_scratch_into(input: [u8], options: Options, mut scratch: InflateScratch, mut out: Vec<u8>,) -> InflatedInto fails { Error }
fn std.compress.deflate.inflate_zlib_consumed_into(input: [u8], options: Options, mut out: Vec<u8>,) -> InflatedInto fails { Error }
fn std.compress.deflate.inflate_zlib_with_scratch_into(input: [u8], options: Options, mut scratch: InflateScratch, mut out: Vec<u8>,) -> u64 fails { Error }
fn std.compress.deflate.inflate_zlib_prefix_with_scratch_into(input: [u8], options: Options, mut scratch: InflateScratch, mut out: Vec<u8>,) -> InflatePrefix fails { Error }
fn std.compress.deflate.inflate_zlib_prefix_into(input: [u8], options: Options, mut out: Vec<u8>,) -> InflatePrefix fails { Error }
fn std.compress.deflate.inflate_zlib_into(input: [u8], options: Options, mut out: Vec<u8>) -> u64 fails { Error }
fn std.compress.deflate.inflate_zlib(input: [u8], options: Options) -> Vec<u8> fails { Error }
fn std.compress.deflate.inflate_into_exact(input: [u8], expected: u64, max_blocks: u64) -> Vec<u8> fails { Error }
fn std.compress.deflate.stored_block_count(n: u64) -> u64
fn std.compress.deflate.deflate_level_with_scratch_into(input: [u8], level: u8, mut scratch: CompressScratch, mut out: Vec<u8>) -> u64
fn std.compress.deflate.deflate_with_scratch_into(input: [u8], mut scratch: CompressScratch, mut out: Vec<u8>) -> u64
fn std.compress.deflate.deflate_zlib_level_with_scratch_into(input: [u8], level: u8, mut scratch: CompressScratch, mut out: Vec<u8>) -> u64
fn std.compress.deflate.deflate_level_into(input: [u8], level: u8, mut out: Vec<u8>)
fn std.compress.deflate.deflate_level(input: [u8], level: u8) -> Vec<u8>
fn std.compress.deflate.deflate_into(input: [u8], mut out: Vec<u8>)
fn std.compress.deflate.deflate(input: [u8]) -> Vec<u8>
fn std.compress.deflate.deflate_zlib_level_into(input: [u8], level: u8, mut out: Vec<u8>) -> u64
fn std.compress.deflate.deflate_zlib_level(input: [u8], level: u8) -> Vec<u8>
fn std.compress.deflate.deflate_zlib_into(input: [u8], mut out: Vec<u8>) -> u64
fn std.compress.deflate.deflate_zlib(input: [u8]) -> Vec<u8>
fn std.compress.deflate.reverse_bits(code: u32, len: u64) -> u32
const std.compress.deflate.CL_ORDER: [u8; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15]
struct std.compress.deflate.BitWriter { acc: u64, nb: u64 }
fn std.compress.deflate.BitWriter.new() -> BitWriter
struct std.compress.deflate.CompressScratch { .. }
fn std.compress.deflate.CompressScratch.new() -> CompressScratch
fn std.compress.deflate.CompressScratch.reset(mut s: CompressScratch)
struct std.compress.deflate.InflateScratch { .. }
fn std.compress.deflate.InflateScratch.new() -> InflateScratch
fn std.compress.deflate.InflateScratch.reset(mut s: InflateScratch)
struct std.compress.deflate.InflatedInto { written: u64, consumed: u64 }
enum std.compress.deflate.InflatePrefix { Complete { written: u64, consumed: u64 }, PrefixReached { written: u64, consumed: u64 }, NeedInput { written: u64, consumed: u64 } }
enum std.compress.deflate.Alphabet { CodeLengths, Literals, Distances }
fn std.compress.deflate.kraft_counts(lengths: [u8], alphabet: Alphabet) -> ([u16; 16], u32, u64) fails { Error }
const std.compress.deflate.LENGTH_BASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258]
const std.compress.deflate.LENGTH_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0]
const std.compress.deflate.DIST_BASE: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577]
const std.compress.deflate.DIST_EXTRA: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13]
const std.compress.gzip.DEFAULT_MAX_OUT: u64 = 67_108_864
const std.compress.gzip.WINDOW: u64 = 32_768
const std.compress.gzip.EMIT_HIGH: u64 = 65_536
const std.compress.gzip.READ_CHUNK: u64 = 65_536
const std.compress.gzip.ROOT_BITS: u64 = 10
enum std.compress.gzip.Error { BadMagic, Corrupt, Truncated, ChecksumMismatch, OutputTooLarge }
struct std.compress.gzip.Options { max_out: u64 = DEFAULT_MAX_OUT }
fn std.compress.gzip.Options.standard() -> Options
enum std.compress.gzip.Phase { Magic, Method, Flags, Mtime, Xfl, Os, ExtraLen, Extra, Name, Comment, HeaderCrc, BlockHeader, StoredLen, StoredData, Compressed, Trailer }
struct std.compress.gzip.Bits { at: u64, buffer: u64, count: u64 }
fn std.compress.gzip.Bits.empty() -> Bits
struct std.compress.gzip.Decoder { .. }
fn std.compress.gzip.Decoder.new() -> Decoder
fn std.compress.gzip.Decoder.with_options(opts: Options) -> Decoder
fn std.compress.gzip.Decoder.bytes_out(d: Decoder) -> u64
fn std.compress.gzip.Decoder.is_finished(d: Decoder) -> bool
fn std.compress.gzip.Decoder.staged_input(d: Decoder) -> u64
fn std.compress.gzip.Decoder.members(d: Decoder) -> u64
fn std.compress.gzip.Decoder.push_bounded(mut d: Decoder, chunk: [u8], max_step_out: u64, mut out: Vec<u8>) -> (u64, u64) fails { Error }
fn std.compress.gzip.Decoder.finish_bounded(mut d: Decoder, max_step: u64, mut out: Vec<u8>) -> u64 fails { Error }
fn std.compress.gzip.Decoder.finish(mut d: Decoder, mut out: Vec<u8>) -> u64 fails { Error }
fn std.compress.gzip.compress_level_with_scratch_into(input: [u8], level: u8, mut scratch: std.compress.deflate.CompressScratch, mut out: Vec<u8>) -> u64
fn std.compress.gzip.compress_with_scratch_into(input: [u8], mut scratch: std.compress.deflate.CompressScratch, mut out: Vec<u8>) -> u64
fn std.compress.gzip.compress_level_into(input: [u8], level: u8, mut out: Vec<u8>) -> u64
fn std.compress.gzip.compress_into(input: [u8], mut out: Vec<u8>) -> u64
fn std.compress.gzip.compress_level(input: [u8], level: u8) -> Vec<u8>
fn std.compress.gzip.compress(input: [u8]) -> Vec<u8>
struct std.compress.gzip.Reader { .. }
fn std.compress.gzip.Reader.open(move fd: std.os.BorrowedFd) -> Reader
fn std.compress.gzip.Reader.with_options(move fd: std.os.BorrowedFd, opts: Options) -> Reader
fn std.compress.gzip.Reader.next(mut r: Reader, mut out: Vec<u8>, max_step: u64) -> Option<u64> needs { std.os.Libc } fails { std.os.Errno, Error }
fn std.compress.gzip.Reader.bytes_out(r: Reader) -> u64
fn std.compress.gzip.decompress_fd(move fd: std.os.BorrowedFd, max_out: u64, sink: [u8] -> bool) -> u64 needs { std.os.Libc } fails { std.os.Errno, Error }
struct std.compress.gzip.Huffman { counts: [u16; 16], symbols: buf<u16>, codes: buf<u32>, table: buf<u32>, root_bits: u64 }
fn std.compress.gzip.decompress_into(input: [u8], max_out: u64, mut out: Vec<u8>) -> u64 fails { Error }
fn std.compress.gzip.decompress(input: [u8], max_out: u64) -> Vec<u8> fails { Error }
const std.compress.zstd.DEFAULT_MAX_OUT: u64 = 67_108_864
enum std.compress.zstd.Error { BadMagic, Corrupt, OutputTooLarge, UnsupportedDict, DictMismatch, WindowTooLarge, ChecksumMismatch, Truncated }
const std.compress.zstd.FRAME_MAGIC: u64 = 0xfd2f_b528
const std.compress.zstd.SKIPPABLE_MAGIC_MIN: u64 = 0x184d_2a50
const std.compress.zstd.SKIPPABLE_MAGIC_MAX: u64 = 0x184d_2a5f
const std.compress.zstd.DICT_MAGIC: u32 = 0xec30_a437u32
const std.compress.zstd.MIN_WINDOW_LOG: u64 = 10
const std.compress.zstd.MAX_DECODE_WINDOW_LOG: u64 = 31
const std.compress.zstd.MAX_DECODE_WINDOW: u64 = 2_147_483_648
const std.compress.zstd.BLOCK_MAX: u64 = 131_072
fn std.compress.zstd.is_skippable_magic(magic: u64) -> bool
struct std.compress.zstd.EncodeOptions { window_log: u64 = 17, checksum: bool = true, content_size: Option<u64> = .None }
fn std.compress.zstd.EncodeOptions.standard() -> EncodeOptions
fn std.compress.zstd.EncodeOptions.small() -> EncodeOptions
enum std.compress.zstd.EncodeError { ContentSizeMismatch }
struct std.compress.zstd.DecodeOptions { max_out: u64 = DEFAULT_MAX_OUT, max_window: u64 = 8_388_608, reject_large_window: bool = false }
fn std.compress.zstd.DecodeOptions.standard() -> DecodeOptions
fn std.compress.zstd.DecodeOptions.strict_window(max_out: u64, max_window: u64) -> DecodeOptions
struct std.compress.zstd.FrameHeaderInfo { window: u64, content_size: Option<u64>, dict_id: u32, has_checksum: bool, single_segment: bool = false, header_len: u64 }
enum std.compress.zstd.BlockKind { Raw, Rle, Compressed }
struct std.compress.zstd.BlockHeader { last: bool, kind: BlockKind, size: u64 }
fn std.compress.zstd.BlockHeader.wire_len(h: BlockHeader) -> u64
struct std.compress.zstd.Dict { .. }
fn std.compress.zstd.Dict.id(d: Dict) -> u32
fn std.compress.zstd.Dict.raw_content(content: [u8]) -> Dict
fn std.compress.zstd.Dict.parse(raw: [u8]) -> Dict fails { Error }
fn std.compress.zstd.Dict.content(d: view Dict) -> [u8] from { d }
struct std.compress.zstd.DecompressScratch { .. }
fn std.compress.zstd.DecompressScratch.new() -> DecompressScratch
struct std.compress.zstd.CompressScratch { .. }
fn std.compress.zstd.CompressScratch.new() -> CompressScratch
fn std.compress.zstd.frame_header_len(descriptor: u8) -> u64 fails { Error }
fn std.compress.zstd.parse_block_header(input: [u8], block_limit: u64) -> BlockHeader fails { Error }
fn std.compress.zstd.decompress(input: [u8], max_out: u64) -> Vec<u8> fails { Error }
fn std.compress.zstd.decompress_with_dict(input: [u8], dict: Dict, max_out: u64) -> Vec<u8> fails { Error }
fn std.compress.zstd.decompress_with_scratch_into(input: [u8], max_out: u64, mut scratch: DecompressScratch, mut out: Vec<u8>) -> u64 fails { Error }
fn std.compress.zstd.decompress_into(input: [u8], max_out: u64, mut out: Vec<u8>) -> u64 fails { Error }
fn std.compress.zstd.parse_frame_descriptor(input: [u8]) -> FrameHeaderInfo fails { Error }
fn std.compress.zstd.inspect_frame_header(input: [u8]) -> FrameHeaderInfo fails { Error }
fn std.compress.zstd.scan_frame(input: [u8]) -> (FrameHeaderInfo, u64) fails { Error }
struct std.compress.zstd.Decoder { .. }
fn std.compress.zstd.Decoder.new() -> Decoder
fn std.compress.zstd.Decoder.with_dict(opts: DecodeOptions, dict: Dict) -> Decoder
fn std.compress.zstd.Decoder.with_options(opts: DecodeOptions) -> Decoder
fn std.compress.zstd.Decoder.push(mut d: Decoder, chunk: [u8], mut out: Vec<u8>) fails { Error }
fn std.compress.zstd.Decoder.push_bounded(mut d: Decoder, chunk: [u8], max_step_out: u64, mut out: Vec<u8>) -> (u64, u64) fails { Error }
fn std.compress.zstd.Decoder.drain_with(mut d: Decoder, chunk: [u8], max_step_out: u64, sink: [u8] -> () from { sink },) -> (u64, u64) fails { Error }
fn std.compress.zstd.Decoder.take_pending(mut d: Decoder, max_len: u64) -> [u8] from { d } fails { Error }
fn std.compress.zstd.Decoder.pending(d: view Decoder, max_len: u64) -> [u8] from { d }
fn std.compress.zstd.Decoder.consume_pending(mut d: Decoder, n: u64) -> u64 fails { Error }
fn std.compress.zstd.Decoder.step(mut d: Decoder, chunk: [u8]) -> u64 fails { Error }
fn std.compress.zstd.Decoder.finish_reuse(mut d: Decoder, mut out: Vec<u8>) -> u64 fails { Error }
fn std.compress.zstd.Decoder.finish_with_reuse(mut d: Decoder, sink: [u8] -> () from { sink },) -> u64 fails { Error }
fn std.compress.zstd.Decoder.finish(move d: Decoder, mut out: Vec<u8>) -> u64 fails { Error }
fn std.compress.zstd.Decoder.finish_with(move d: Decoder, sink: [u8] -> () from { sink },) -> u64 fails { Error }
fn std.compress.zstd.Decoder.bytes_out(d: Decoder) -> u64
fn std.compress.zstd.Decoder.frames(d: Decoder) -> u64
fn std.compress.zstd.Decoder.window_slides(d: Decoder) -> u64
fn std.compress.zstd.Decoder.reset(mut d: Decoder)
const std.compress.zstd.ONESHOT_WINDOW_LOG: u64 = 22
fn std.compress.zstd.compress_with_scratch_into(input: [u8], mut scratch: CompressScratch, mut out: Vec<u8>) -> u64
fn std.compress.zstd.compress_with_scratch(input: [u8], mut scratch: CompressScratch) -> Vec<u8>
fn std.compress.zstd.compress(input: [u8]) -> Vec<u8>
fn std.compress.zstd.compress_into(input: [u8], mut out: Vec<u8>) -> u64
struct std.compress.zstd.Encoder { .. }
fn std.compress.zstd.Encoder.new() -> Encoder
fn std.compress.zstd.Encoder.with_options(opts: EncodeOptions) -> Encoder
fn std.compress.zstd.Encoder.with_dict(opts: EncodeOptions, dict: Dict) -> Encoder
fn std.compress.zstd.write_frame_header(opts: EncodeOptions, dict_id: u32, compact: bool, mut out: Vec<u8>)
fn std.compress.zstd.Encoder.push(mut e: Encoder, chunk: [u8], mut out: Vec<u8>)
fn std.compress.zstd.Encoder.flush(mut e: Encoder, mut out: Vec<u8>)
fn std.compress.zstd.Encoder.finish_reuse(mut e: Encoder, mut out: Vec<u8>) fails { EncodeError }
fn std.compress.zstd.Encoder.finish(move e: Encoder, mut out: Vec<u8>) fails { EncodeError }
fn std.compress.zstd.Encoder.bytes_in(e: Encoder) -> u64
fn std.compress.zstd.Encoder.reset(mut e: Encoder)
fn std.compress.zstd.compress_with_dict_options(input: [u8], dict: Dict, opts: EncodeOptions) -> Vec<u8>
fn std.compress.zstd.compress_with_dict(input: [u8], dict: Dict) -> Vec<u8>
trait std.Copy
trait std.Clone
trait std.Discard
trait std.Storable
service std.Unsafe
trait std.Portable
trait std.Shareable
trait std.Show
fn std.Show.show(x: Self, mut s: str)
impl std.Show for ()
impl std.Show for bool
impl std.Show for u8
impl std.Show for u16
impl std.Show for u32
impl std.Show for u64
impl std.Show for i8
impl std.Show for i16
impl std.Show for i32
impl std.Show for i64
impl std.Show for str
impl std.Show for f64
impl std.Show for f32
fn std.num.min<T: std.Ord>(move a: T, move b: T) -> T
fn std.num.max<T: std.Ord>(move a: T, move b: T) -> T
fn std.num.clamp<T: std.Ord>(move x: T, move lo: T, move hi: T) -> T
fn std.cpu.has_avx512_v4() -> bool
fn std.cpu.has_avx512_vnni() -> bool
fn std.cpu.has_avx512_vbmi2() -> bool
fn std.cpu.has_avx512_bitalg() -> bool
const std.crypto.AEAD_NONCE_LEN: u64 = 12
const std.crypto.AEAD_TAG_LEN: u64 = 16
enum std.crypto.AeadSealError { InputTooLong }
enum std.crypto.AeadOpenError { BadTag, InputTooLong }
enum std.crypto.AeadError { BadTag, InvalidKeyLength, InvalidNonceLength, InputTooLong }
const std.crypto.AES128_KEY_LEN: u64 = 16
const std.crypto.AES256_KEY_LEN: u64 = 32
const std.crypto.AES_BLOCK_LEN: u64 = 16
const std.crypto.AES_GCM_MAX_LEN: u64 = (1u64 << 36) - 32
const std.crypto.AES_GCM_MAX_AAD: u64 = std.u64.MAX >> 3
struct std.crypto.AesGcmKey { .. }
fn std.crypto.AesGcmKey.new(key: [u8]) -> AesGcmKey fails { AeadError }
fn std.crypto.AesGcmKey.init_in_place(mut k: AesGcmKey, key: [u8]) fails { AeadError }
fn std.crypto.AesGcmKey.wipe(mut k: AesGcmKey)
fn std.crypto.AesGcmKey.is_wiped(k: AesGcmKey) -> bool
fn std.crypto.AesGcmKey.rounds(k: AesGcmKey) -> u8
fn std.crypto.AesGcmKey.planes_len(k: AesGcmKey) -> u64
fn std.crypto.AesGcmKey.has_hw(k: AesGcmKey) -> bool requires k.rounds == 10u8 || k.rounds == 14u8
struct std.crypto.AesGcmHoisted { .. }
fn std.crypto.AesGcmHoisted.new() -> AesGcmHoisted
fn std.crypto.AesGcmHoisted.zeroize(mut h: AesGcmHoisted)
fn std.crypto.AesGcmKey.prepare_hoisted(k: AesGcmKey, mut h: AesGcmHoisted, powers: u64) requires (k.rounds == 10u8 || k.rounds == 14u8) && (powers == 1 || powers == 4 || powers == 8)
fn std.crypto.AesGcmHoisted.seal_spans(h: AesGcmHoisted, nonce: [u8; 12], aad: [u8], s0: [u8], s1: [u8], s2: [u8], mut out: std.bytes.Bytes,) fails { AeadError } requires (h.key.rounds == 10u8 || h.key.rounds == 14u8) && (h.powers == 1 || h.powers == 4 || h.powers == 8)
fn std.crypto.AesGcmKey.seal_spans(k: AesGcmKey, nonce: [u8; 12], aad: [u8], s0: [u8], s1: [u8], s2: [u8], mut out: std.bytes.Bytes,) fails { AeadError } requires k.rounds == 10u8 || k.rounds == 14u8
fn std.crypto.AesGcmKey.seal(k: AesGcmKey, nonce: [u8], aad: [u8], plain: [u8], mut out: std.bytes.Bytes,) fails { AeadError } requires k.rounds == 10u8 || k.rounds == 14u8
fn std.crypto.AesGcmKey.seal_into(k: AesGcmKey, nonce: [u8; 12], aad: [u8], plain: [u8], mut out: [u8],) fails { AeadError } requires (k.rounds == 10u8 || k.rounds == 14u8) && out.len >= 16 && out.len - 16 == plain.len
fn std.crypto.AesGcmKey.open(k: AesGcmKey, nonce: [u8], aad: [u8], sealed: [u8], mut out: std.bytes.Bytes,) fails { AeadError }
impl std.crypto.Wipe for std.crypto.AesGcmKey
fn std.crypto.aes_gcm_seal(key: [u8], nonce: [u8], aad: [u8], plain: [u8], mut out: std.bytes.Bytes,) fails { AeadError }
fn std.crypto.aes_gcm_open(key: [u8], nonce: [u8], aad: [u8], sealed: [u8], mut out: std.bytes.Bytes,) fails { AeadError }
const std.crypto.ARGON2_VERSION_13: u32 = 0x13u32
const std.crypto.ARGON2_BLOCK_BYTES: u64 = 1024u64
const std.crypto.ARGON2_BLOCK_WORDS: u64 = 128u64
const std.crypto.ARGON2_SYNC_POINTS: u32 = 4u32
const std.crypto.ARGON2_MIN_PARALLELISM: u32 = 1u32
const std.crypto.ARGON2_MAX_PARALLELISM: u32 = 0x00ff_ffffu32
const std.crypto.ARGON2_MIN_ITERATIONS: u32 = 1u32
const std.crypto.ARGON2_MIN_SALT_LEN: u64 = 8u64
const std.crypto.ARGON2_MIN_TAG_LEN: u64 = 4u64
const std.crypto.ARGON2_MAX_TAG_LEN: u64 = 0xffff_ffffu64
const std.crypto.ARGON2_MAX_INPUT_LEN: u64 = 0xffff_ffffu64
const std.crypto.ARGON2_DEFAULT_TAG_LEN: u64 = 32u64
enum std.crypto.Argon2Variant { Argon2d, Argon2i, Argon2id }
fn std.crypto.Argon2Variant.type_id(variant: Argon2Variant) -> u32
enum std.crypto.Argon2Error { InvalidParallelism, InvalidIterations, MemoryTooSmall, PasswordTooLong, SaltTooShort, SaltTooLong, SecretTooLong, AssociatedDataTooLong, TagTooShort, TagTooLong }
struct std.crypto.Argon2Params { mem_kib: u32, iterations: u32, parallelism: u32, variant: Argon2Variant = Argon2Variant.Argon2id }
fn std.crypto.Argon2Params.rfc9106_first() -> Argon2Params
fn std.crypto.Argon2Params.rfc9106_second() -> Argon2Params
fn std.crypto.Argon2Params.validate(params: Argon2Params) fails { Argon2Error }
fn std.crypto.argon2_into(password: [u8], salt: [u8], secret: [u8], associated_data: [u8], params: Argon2Params, mut out: [u8],) fails { Argon2Error }
fn std.crypto.argon2(password: [u8], salt: [u8], secret: [u8], associated_data: [u8], params: Argon2Params, out_len: u64,) -> Vec<u8> fails { Argon2Error }
fn std.crypto.argon2id_into(password: [u8], salt: [u8], mem_kib: u32, iterations: u32, parallelism: u32, mut out: [u8],) fails { Argon2Error }
fn std.crypto.argon2id(password: [u8], salt: [u8], mem_kib: u32, iterations: u32, parallelism: u32, out_len: u64,) -> Vec<u8> fails { Argon2Error }
const std.crypto.BLAKE2B_BLOCK_LEN: u64 = 128
const std.crypto.BLAKE2B_OUT_LEN: u64 = 64
const std.crypto.BLAKE2B_MAX_KEY_LEN: u64 = 64
enum std.crypto.Blake2bError { InvalidOutputLength, InvalidKeyLength }
struct std.crypto.Blake2b { .. }
fn std.crypto.Blake2b.new() -> Blake2b
fn std.crypto.Blake2b.new_with_len(out_len: u64) -> Blake2b fails { Blake2bError }
fn std.crypto.Blake2b.new_keyed(key: [u8], out_len: u64) -> Blake2b fails { Blake2bError }
fn std.crypto.Blake2b.out_len(h: Blake2b) -> u64
fn std.crypto.Blake2b.is_wiped(h: Blake2b) -> bool
fn std.crypto.Blake2b.update(mut h: Blake2b, data: [u8]) requires !h.wiped
fn std.crypto.Blake2b.wipe(mut h: Blake2b)
fn std.crypto.Blake2b.fork(h: Blake2b) -> Blake2b
fn std.crypto.Blake2b.finish_into_wipe(mut h: Blake2b, mut out: [u8]) requires !h.wiped && out.len >= h.out_len
fn std.crypto.Blake2b.finish_into(h: Blake2b, mut out: [u8]) requires !h.wiped && out.len == h.out_len
fn std.crypto.Blake2b.finish(mut h: Blake2b) -> [u8; 64] requires !h.wiped && h.out_len == BLAKE2B_OUT_LEN
impl std.crypto.Wipe for std.crypto.Blake2b
fn std.crypto.blake2b_512(data: [u8]) -> [u8; 64]
fn std.crypto.blake2b_512_keyed(key: [u8], data: [u8]) -> [u8; 64] fails { Blake2bError }
fn std.crypto.blake2b_into(data: [u8], mut out: [u8]) fails { Blake2bError }
fn std.crypto.blake2b_keyed_into(key: [u8], data: [u8], mut out: [u8]) fails { Blake2bError }
fn std.crypto.blake2b_keyed(key: [u8], data: [u8], out_len: u64) -> Vec<u8> fails { Blake2bError }
fn std.crypto.blake2b(data: [u8], out_len: u64) -> Vec<u8> fails { Blake2bError }
const std.crypto.BLAKE2S_BLOCK_LEN: u64 = 64
const std.crypto.BLAKE2S_OUT_LEN: u64 = 32
const std.crypto.BLAKE2S_MAX_KEY_LEN: u64 = 32
enum std.crypto.Blake2sError { InvalidOutputLength, InvalidKeyLength }
struct std.crypto.Blake2s { .. }
fn std.crypto.Blake2s.new() -> Blake2s
fn std.crypto.Blake2s.new_with_len(out_len: u64) -> Blake2s fails { Blake2sError }
fn std.crypto.Blake2s.new_keyed(key: [u8], out_len: u64) -> Blake2s fails { Blake2sError }
fn std.crypto.Blake2s.out_len(h: Blake2s) -> u64
fn std.crypto.Blake2s.is_wiped(h: Blake2s) -> bool
fn std.crypto.Blake2s.update(mut h: Blake2s, data: [u8]) requires !h.wiped
fn std.crypto.Blake2s.wipe(mut h: Blake2s)
fn std.crypto.Blake2s.fork(h: Blake2s) -> Blake2s
fn std.crypto.Blake2s.finish_into_wipe(mut h: Blake2s, mut out: [u8]) requires !h.wiped && out.len >= h.out_len
fn std.crypto.Blake2s.finish_into(h: Blake2s, mut out: [u8]) requires !h.wiped && out.len == h.out_len
fn std.crypto.Blake2s.finish(mut h: Blake2s) -> [u8; 32] requires !h.wiped && h.out_len == BLAKE2S_OUT_LEN
impl std.crypto.Wipe for std.crypto.Blake2s
fn std.crypto.blake2s_256(data: [u8]) -> [u8; 32]
fn std.crypto.blake2s_256_keyed(key: [u8], data: [u8]) -> [u8; 32] fails { Blake2sError }
fn std.crypto.blake2s_into(data: [u8], mut out: [u8]) fails { Blake2sError }
fn std.crypto.blake2s_keyed_into(key: [u8], data: [u8], mut out: [u8]) fails { Blake2sError }
fn std.crypto.blake2s_keyed(key: [u8], data: [u8], out_len: u64) -> Vec<u8> fails { Blake2sError }
fn std.crypto.blake2s(data: [u8], out_len: u64) -> Vec<u8> fails { Blake2sError }
const std.crypto.CHACHA20_KEY_LEN: u64 = 32
const std.crypto.CHACHA20_BLOCK_LEN: u64 = 64
const std.crypto.POLY1305_KEY_LEN: u64 = 32
const std.crypto.CHACHA20_POLY1305_MAX_LEN: u64 = 64u64 * 0xffff_ffffu64
fn std.crypto.chacha20_block(key: [u8; 32], counter: u32, nonce: [u8; 12], mut out: [u8]) requires out.len == 64
fn std.crypto.chacha20_xor(key: [u8; 32], counter: u32, nonce: [u8], data: [u8], mut out: std.bytes.Bytes) fails { AeadError }
fn std.crypto.chacha20_xor_into(key: [u8; 32], counter: u32, nonce: [u8; 12], data: [u8], mut out: [u8],) fails { AeadSealError } requires out.len == data.len
fn std.crypto.poly1305_mac(key: [u8; 32], msg: [u8], mut tag: [u8]) requires tag.len == 16
fn std.crypto.chacha20_poly1305_seal_spans(key: [u8; 32], nonce: [u8; 12], aad: [u8], s0: [u8], s1: [u8], s2: [u8], mut out: std.bytes.Bytes,) fails { AeadSealError }
fn std.crypto.chacha20_poly1305_seal(key: [u8; 32], nonce: [u8; 12], aad: [u8], plain: [u8], mut out: std.bytes.Bytes,) fails { AeadSealError }
fn std.crypto.chacha20_poly1305_seal_into(key: [u8; 32], nonce: [u8; 12], aad: [u8], plain: [u8], mut out: [u8],) fails { AeadSealError } requires out.len >= 16 && out.len - 16 == plain.len
fn std.crypto.chacha20_poly1305_open(key: [u8; 32], nonce: [u8; 12], aad: [u8], sealed: [u8], mut out: std.bytes.Bytes,) fails { AeadOpenError }
fn std.crypto.chacha20_poly1305_open_into(key: [u8; 32], nonce: [u8; 12], aad: [u8], sealed: [u8], mut out: [u8],) fails { AeadOpenError } requires sealed.len >= 16 && out.len == sealed.len - 16
fn std.crypto.ct_eq(a: [u8], b: [u8]) -> bool
fn std.crypto.ct_eq_fixed(a: [u8], b: [u8]) -> bool requires a.len == b.len
fn std.crypto.ct_carry_u64(a: u64, b: u64, sum: u64) -> u64
fn std.crypto.ct_add_carry_u64(a: u64, b: u64, carry: u64) -> (u64, u64)
fn std.crypto.ct_borrow_u64(a: u64, b: u64, diff: u64) -> u64
fn std.crypto.ct_add_wide(a: std.u64.Wide, b: std.u64.Wide) -> std.u64.Wide
fn std.crypto.ct_is_zero_u64(x: u64) -> u64
fn std.crypto.ct_select_u8(bit: u8, a: u8, b: u8) -> u8
fn std.crypto.ct_select_u32(bit: u32, a: u32, b: u32) -> u32
fn std.crypto.ct_mask_u64(bit: u64) -> u64
fn std.crypto.ct_pick_u64(mask: u64, a: u64, b: u64) -> u64
fn std.crypto.ct_select_u64(bit: u64, a: u64, b: u64) -> u64
fn std.crypto.ct_copy_if(bit: u8, mut dst: [u8], src: [u8]) requires dst.len == src.len
enum std.crypto.SignatureCheck { Valid, Invalid }
fn std.crypto.ed_key_equal(a: [u8; 32], b: [u8; 32]) -> bool
fn std.crypto.ed25519_verify_bytes(key: [u8; 32], message: [u8], signature: [u8]) -> SignatureCheck
fn std.crypto.ed25519_verify(key: [u8; 32], message: Vec<u8>, signature: Vec<u8>) -> SignatureCheck
fn std.crypto.ed25519_public_slice(seed: [u8]) -> [u8; 32] requires seed.len == 32
fn std.crypto.ed25519_public(seed: [u8; 32]) -> [u8; 32]
fn std.crypto.ed25519_sign_slice(seed: [u8], message: [u8]) -> [u8; 64] requires seed.len == 32
fn std.crypto.ed25519_sign_bytes(seed: [u8; 32], message: [u8]) -> [u8; 64]
fn std.crypto.ed25519_sign(seed: [u8; 32], message: Vec<u8>) -> Vec<u8>
fn std.crypto.ed25519_keygen() -> [u8; 32] needs { std.sys.Random } fails { std.os.Errno }
fn std.crypto.ed25519_create_key_file(path: str) -> [u8; 32] needs { std.os.Libc, std.sys.Random } fails { std.os.Errno }
const std.crypto.HKDF_MAX_BLOCKS: u64 = 255
const std.crypto.HKDF_SHA256_MAX_LEN: u64 = HKDF_MAX_BLOCKS * HMAC_SHA256_LEN
const std.crypto.HKDF_SHA384_MAX_LEN: u64 = HKDF_MAX_BLOCKS * HMAC_SHA384_LEN
const std.crypto.HKDF_SHA512_MAX_LEN: u64 = HKDF_MAX_BLOCKS * HMAC_SHA512_LEN
enum std.crypto.HkdfError { OutputTooLong }
fn std.crypto.hkdf_sha256_extract_into(salt: [u8], ikm: [u8], mut prk: [u8]) requires prk.len == HMAC_SHA256_LEN
fn std.crypto.hkdf_sha384_extract_into(salt: [u8], ikm: [u8], mut prk: [u8]) requires prk.len == HMAC_SHA384_LEN
fn std.crypto.hkdf_sha512_extract_into(salt: [u8], ikm: [u8], mut prk: [u8]) requires prk.len == HMAC_SHA512_LEN
fn std.crypto.hkdf_sha256_extract(salt: [u8], ikm: [u8]) -> [u8; 32]
fn std.crypto.hkdf_sha384_extract(salt: [u8], ikm: [u8]) -> [u8; 48]
fn std.crypto.hkdf_sha512_extract(salt: [u8], ikm: [u8]) -> [u8; 64]
fn std.crypto.hkdf_sha256_expand_into(prk: [u8], info: [u8], mut okm: [u8]) fails { HkdfError }
fn std.crypto.hkdf_sha384_expand_into(prk: [u8], info: [u8], mut okm: [u8]) fails { HkdfError }
fn std.crypto.hkdf_sha512_expand_into(prk: [u8], info: [u8], mut okm: [u8]) fails { HkdfError }
fn std.crypto.hkdf_sha256_expand(prk: [u8], info: [u8], len: u64) -> Vec<u8> fails { HkdfError }
fn std.crypto.hkdf_sha384_expand(prk: [u8], info: [u8], len: u64) -> Vec<u8> fails { HkdfError }
fn std.crypto.hkdf_sha512_expand(prk: [u8], info: [u8], len: u64) -> Vec<u8> fails { HkdfError }
const std.crypto.HMAC_SHA1_LEN: u64 = 20
const std.crypto.HMAC_SHA256_LEN: u64 = 32
const std.crypto.HMAC_SHA384_LEN: u64 = 48
const std.crypto.HMAC_SHA512_LEN: u64 = 64
struct std.crypto.HmacSha256 { .. }
fn std.crypto.HmacSha256.new(key: [u8]) -> HmacSha256
fn std.crypto.HmacSha256.update(mut m: HmacSha256, data: [u8]) requires !m.inner.is_wiped()
fn std.crypto.HmacSha256.wipe(mut m: HmacSha256)
fn std.crypto.HmacSha256.is_wiped(m: HmacSha256) -> bool
fn std.crypto.HmacSha256.finish_into_wipe(mut m: HmacSha256, mut out: [u8]) requires !m.inner.is_wiped() && !m.outer.is_wiped() && out.len >= HMAC_SHA256_LEN
fn std.crypto.HmacSha256.fork(m: HmacSha256) -> HmacSha256
fn std.crypto.HmacSha256.finish_into(m: HmacSha256, mut out: [u8]) requires !m.inner.is_wiped() && !m.outer.is_wiped() && out.len == HMAC_SHA256_LEN
fn std.crypto.HmacSha256.finish(mut m: HmacSha256) -> [u8; 32] requires !m.inner.is_wiped() && !m.outer.is_wiped()
impl std.crypto.Wipe for std.crypto.HmacSha256
struct std.crypto.HmacSha384 { .. }
fn std.crypto.HmacSha384.new(key: [u8]) -> HmacSha384
fn std.crypto.HmacSha384.update(mut m: HmacSha384, data: [u8]) requires !m.inner.is_wiped()
fn std.crypto.HmacSha384.wipe(mut m: HmacSha384)
fn std.crypto.HmacSha384.is_wiped(m: HmacSha384) -> bool
fn std.crypto.HmacSha384.finish_into_wipe(mut m: HmacSha384, mut out: [u8]) requires !m.inner.is_wiped() && !m.outer.is_wiped() && out.len >= HMAC_SHA384_LEN
fn std.crypto.HmacSha384.fork(m: HmacSha384) -> HmacSha384
fn std.crypto.HmacSha384.finish_into(m: HmacSha384, mut out: [u8]) requires !m.inner.is_wiped() && !m.outer.is_wiped() && out.len == HMAC_SHA384_LEN
fn std.crypto.HmacSha384.finish(mut m: HmacSha384) -> [u8; 48] requires !m.inner.is_wiped() && !m.outer.is_wiped()
impl std.crypto.Wipe for std.crypto.HmacSha384
struct std.crypto.HmacSha512 { .. }
fn std.crypto.HmacSha512.new(key: [u8]) -> HmacSha512
fn std.crypto.HmacSha512.update(mut m: HmacSha512, data: [u8]) requires !m.inner.is_wiped()
fn std.crypto.HmacSha512.wipe(mut m: HmacSha512)
fn std.crypto.HmacSha512.is_wiped(m: HmacSha512) -> bool
fn std.crypto.HmacSha512.finish_into_wipe(mut m: HmacSha512, mut out: [u8]) requires !m.inner.is_wiped() && !m.outer.is_wiped() && out.len >= HMAC_SHA512_LEN
fn std.crypto.HmacSha512.fork(m: HmacSha512) -> HmacSha512
fn std.crypto.HmacSha512.finish_into(m: HmacSha512, mut out: [u8]) requires !m.inner.is_wiped() && !m.outer.is_wiped() && out.len == HMAC_SHA512_LEN
fn std.crypto.HmacSha512.finish(mut m: HmacSha512) -> [u8; 64] requires !m.inner.is_wiped() && !m.outer.is_wiped()
impl std.crypto.Wipe for std.crypto.HmacSha512
fn std.crypto.hmac_sha1_into(key: [u8], data: [u8], mut out: [u8]) requires out.len == HMAC_SHA1_LEN
fn std.crypto.hmac_sha256_into(key: [u8], data: [u8], mut out: [u8]) requires out.len == HMAC_SHA256_LEN
fn std.crypto.hmac_sha384_into(key: [u8], data: [u8], mut out: [u8]) requires out.len == HMAC_SHA384_LEN
fn std.crypto.hmac_sha512_into(key: [u8], data: [u8], mut out: [u8]) requires out.len == HMAC_SHA512_LEN
fn std.crypto.hmac_sha1(key: [u8], data: [u8]) -> [u8; 20]
fn std.crypto.hmac_sha256(key: [u8], data: [u8]) -> [u8; 32]
fn std.crypto.hmac_sha384(key: [u8], data: [u8]) -> [u8; 48]
fn std.crypto.hmac_sha512(key: [u8], data: [u8]) -> [u8; 64]
fn std.crypto.hmac_sha1_verify(key: [u8], data: [u8], tag: [u8]) -> bool
fn std.crypto.hmac_sha256_verify(key: [u8], data: [u8], tag: [u8]) -> bool
fn std.crypto.hmac_sha384_verify(key: [u8], data: [u8], tag: [u8]) -> bool
fn std.crypto.hmac_sha512_verify(key: [u8], data: [u8], tag: [u8]) -> bool
const std.crypto.MD5_LEN: u64 = 16
fn std.crypto.md5_into(data: [u8], mut out: [u8]) requires out.len == MD5_LEN
fn std.crypto.md5(data: [u8]) -> [u8; 16]
const std.crypto.PBKDF2_SHA1_MAX_LEN: u64 = 85_899_345_900u64
const std.crypto.PBKDF2_SHA256_MAX_LEN: u64 = 137_438_953_440u64
const std.crypto.PBKDF2_SHA512_MAX_LEN: u64 = 274_877_906_880u64
enum std.crypto.Pbkdf2Error { InvalidIterations, EmptyOutput, OutputTooLong }
fn std.crypto.pbkdf2_hmac_sha256_into(password: [u8], salt: [u8], iterations: u32, mut out: [u8],) fails { Pbkdf2Error }
fn std.crypto.pbkdf2_hmac_sha256(password: [u8], salt: [u8], iterations: u32, out_len: u64,) -> Vec<u8> fails { Pbkdf2Error }
fn std.crypto.pbkdf2_hmac_sha512_into(password: [u8], salt: [u8], iterations: u32, mut out: [u8],) fails { Pbkdf2Error }
fn std.crypto.pbkdf2_hmac_sha512(password: [u8], salt: [u8], iterations: u32, out_len: u64,) -> Vec<u8> fails { Pbkdf2Error }
fn std.crypto.pbkdf2_hmac_sha1_into(password: [u8], salt: [u8], iterations: u32, mut out: [u8],) fails { Pbkdf2Error }
fn std.crypto.pbkdf2_hmac_sha1(password: [u8], salt: [u8], iterations: u32, out_len: u64,) -> Vec<u8> fails { Pbkdf2Error }
struct std.Redacted<T> { .. }
fn std.Redacted.new<T>(move value: T) -> std.Redacted<T>
fn std.Redacted.expose<T>(r: std.Redacted<T>) -> view T from { r }
fn std.Redacted.into_inner<T>(move r: std.Redacted<T>) -> T
fn std.Redacted.eq_bytes<T: std.crypto.SecretBytes>(r: std.Redacted<T>, candidate: [u8]) -> bool
fn std.Redacted.eq_str(r: std.Redacted<str>, candidate: str) -> bool
impl<T: ?Discard> std.Show for std.Redacted<T>
const std.crypto.SCRYPT_MIN_LOG_N: u8 = 1u8
const std.crypto.SCRYPT_MAX_LOG_N: u8 = 22u8
const std.crypto.SCRYPT_MIN_R: u32 = 1u32
const std.crypto.SCRYPT_MIN_P: u32 = 1u32
const std.crypto.SCRYPT_MAX_RP: u64 = 1_073_741_823u64
const std.crypto.SCRYPT_DEFAULT_MAX_MEM: u64 = 134_217_728u64
const std.crypto.SCRYPT_MAX_OUT_LEN: u64 = PBKDF2_SHA256_MAX_LEN
enum std.crypto.ScryptError { InvalidLogN, InvalidBlockSize, InvalidParallelism, MemoryLimitExceeded, EmptyOutput, OutputTooLong }
struct std.crypto.ScryptParams { .. }
fn std.crypto.ScryptParams.new(log_n: u8, r: u32, p: u32, max_mem: u64 = SCRYPT_DEFAULT_MAX_MEM,) -> ScryptParams fails { ScryptError }
fn std.crypto.ScryptParams.interactive() -> ScryptParams
fn std.crypto.ScryptParams.owasp() -> ScryptParams
fn std.crypto.ScryptParams.log_n(params: ScryptParams) -> u8
fn std.crypto.ScryptParams.r(params: ScryptParams) -> u32
fn std.crypto.ScryptParams.p(params: ScryptParams) -> u32
fn std.crypto.ScryptParams.memory_bytes(params: ScryptParams) -> u64
fn std.crypto.scrypt_into(password: [u8], salt: [u8], params: ScryptParams, mut out: [u8],) fails { ScryptError }
fn std.crypto.scrypt(password: [u8], salt: [u8], params: ScryptParams, out_len: u64,) -> Vec<u8> fails { ScryptError }
trait std.crypto.Wipe
fn std.crypto.Wipe.wipe_in_place(mut x: Self)
fn std.crypto.Wipe.wipe_blank() -> Self
fn std.crypto.Wipe.wipe_transfer(mut src: Self, mut dst: Self)
trait std.crypto.SecretBytes
fn std.crypto.SecretBytes.as_secret_bytes(x: Self) -> [u8] from { x }
trait std.crypto.SecretStruct
linear struct std.crypto.Secret<T> { .. }
impl<T: ?Discard> std.Show for std.crypto.Secret<T>
fn std.crypto.Secret.new<T: Wipe>(move value: T) -> Secret<T>
fn std.crypto.Secret.init_with<T: Wipe>(move initial: T, init: (mut T) -> () from { init }) -> Secret<T>
fn std.crypto.Secret.from_mut<T: Wipe>(mut src: T) -> Secret<T>
fn std.crypto.Secret.expose_bytes<T: SecretBytes>(s: Secret<T>) -> [u8] from { s }
fn std.crypto.Secret.with_bytes<T: SecretBytes, R: ?Discard>(s: Secret<T>, f: [u8] -> R from { f }) -> R
fn std.crypto.Secret.with_bytes_try<T: SecretBytes, R: ?Discard>(s: Secret<T>, f: [u8] -> R from { f } fails E) -> R fails E
fn std.crypto.Secret.with_secret<T: SecretStruct, R: ?Discard>(s: Secret<T>, f: view T -> R from { f }) -> R
fn std.crypto.Secret.with_secret_try<T: SecretStruct, R: ?Discard>(s: Secret<T>, f: view T -> R from { f } fails E) -> R fails E
fn std.crypto.Secret.sip_hash13(s: Secret<SipKey>, data: [u8]) -> u64
fn std.crypto.Secret.sip_hash13_le(s: Secret<SipKey>, v: u64, n: u64) -> u64 requires n <= 8
fn std.crypto.Secret.sip_hash24(s: Secret<SipKey>, data: [u8]) -> u64
fn std.crypto.Secret.ed25519_keygen() -> Secret<[u8; 32]> needs { std.sys.Random } fails { std.os.Errno }
fn std.crypto.Secret.ed25519_public(s: Secret<[u8; 32]>) -> [u8; 32]
fn std.crypto.Secret.ed25519_sign_bytes(s: Secret<[u8; 32]>, message: [u8]) -> [u8; 64]
fn std.crypto.Secret.zeroize<T: Wipe>(mut s: Secret<T>)
fn std.crypto.Secret.wipe<T: Wipe>(move s: Secret<T>)
fn std.crypto.Secret.wipe_with<T: Wipe>(move s: Secret<T>, f: (mut T) -> () from { f })
impl std.crypto.SecretBytes for [u8; 12]
impl std.crypto.SecretBytes for [u8; 16]
impl std.crypto.SecretBytes for [u8; 32]
impl std.crypto.SecretBytes for [u8; 48]
impl std.crypto.SecretBytes for [u8; 64]
impl std.crypto.SecretBytes for std.bytes.Bytes
impl std.crypto.SecretBytes for Vec<u8>
impl std.crypto.Wipe for [u8; 12]
impl std.crypto.Wipe for [u8; 16]
impl std.crypto.Wipe for [u8; 32]
impl std.crypto.Wipe for [u8; 48]
impl std.crypto.Wipe for [u8; 64]
impl std.crypto.Wipe for std.bytes.Bytes
impl std.crypto.Wipe for Vec<u8>
struct std.crypto.Sha1 { .. }
fn std.crypto.Sha1.new() -> Sha1
fn std.crypto.Sha1.update(mut h: Sha1, data: [u8]) requires !h.wiped
fn std.crypto.Sha1.wipe(mut h: Sha1)
fn std.crypto.Sha1.reset(mut h: Sha1)
fn std.crypto.Sha1.is_wiped(h: Sha1) -> bool
fn std.crypto.Sha1.finish_into_wipe(mut h: Sha1, mut out: [u8]) requires !h.wiped && out.len >= 20
fn std.crypto.Sha1.finish_into(h: Sha1, mut out: [u8]) requires !h.wiped && out.len == 20
fn std.crypto.Sha1.finish(mut h: Sha1) -> [u8; 20] requires !h.wiped
fn std.crypto.sha1_into(data: [u8], mut out: [u8]) requires out.len == 20
fn std.crypto.sha1(data: [u8]) -> [u8; 20] requires data.len < (1u64 << 61)
struct std.crypto.Sha256 { .. }
fn std.crypto.Sha256.new() -> Sha256
fn std.crypto.Sha256.update(mut h: Sha256, data: [u8]) requires !h.wiped
fn std.crypto.Sha256.wipe(mut h: Sha256)
fn std.crypto.Sha256.reset(mut h: Sha256)
fn std.crypto.Sha256.is_wiped(h: Sha256) -> bool
fn std.crypto.Sha256.finish_into_wipe(mut h: Sha256, mut out: [u8]) requires !h.wiped && out.len >= 32
fn std.crypto.Sha256.finish_into(h: Sha256, mut out: [u8]) requires !h.wiped && out.len == 32
fn std.crypto.Sha256.finish(mut h: Sha256) -> [u8; 32] requires !h.wiped
fn std.crypto.sha256_into(data: [u8], mut out: [u8]) requires out.len == 32
fn std.crypto.sha256(data: [u8]) -> [u8; 32]
const std.crypto.SHA3_224_LEN: u64 = 28
const std.crypto.SHA3_224_RATE: u64 = 144
const std.crypto.SHA3_256_LEN: u64 = 32
const std.crypto.SHA3_256_RATE: u64 = 136
const std.crypto.SHA3_384_LEN: u64 = 48
const std.crypto.SHA3_384_RATE: u64 = 104
const std.crypto.SHA3_512_LEN: u64 = 64
const std.crypto.SHA3_512_RATE: u64 = 72
const std.crypto.SHAKE128_RATE: u64 = 168
const std.crypto.SHAKE256_RATE: u64 = 136
const std.crypto.KECCAK256_LEN: u64 = 32
const std.crypto.KECCAK256_RATE: u64 = 136
struct std.crypto.Sha3_224 { .. }
fn std.crypto.Sha3_224.new() -> Sha3_224
fn std.crypto.Sha3_224.is_wiped(h: Sha3_224) -> bool
fn std.crypto.Sha3_224.update(mut h: Sha3_224, data: [u8]) requires !h.inner.wiped
fn std.crypto.Sha3_224.fork(h: Sha3_224) -> Sha3_224 requires !h.inner.wiped
fn std.crypto.Sha3_224.wipe(mut h: Sha3_224)
fn std.crypto.Sha3_224.finish_into(h: Sha3_224, mut out: [u8]) requires !h.inner.wiped && out.len == SHA3_224_LEN
fn std.crypto.Sha3_224.finish_into_wipe(mut h: Sha3_224, mut out: [u8]) requires !h.inner.wiped && out.len >= SHA3_224_LEN
fn std.crypto.Sha3_224.finish(mut h: Sha3_224) -> [u8; 28] requires !h.inner.wiped
impl std.crypto.Wipe for std.crypto.Sha3_224
struct std.crypto.Sha3_256 { .. }
fn std.crypto.Sha3_256.new() -> Sha3_256
fn std.crypto.Sha3_256.is_wiped(h: Sha3_256) -> bool
fn std.crypto.Sha3_256.update(mut h: Sha3_256, data: [u8]) requires !h.inner.wiped
fn std.crypto.Sha3_256.fork(h: Sha3_256) -> Sha3_256 requires !h.inner.wiped
fn std.crypto.Sha3_256.wipe(mut h: Sha3_256)
fn std.crypto.Sha3_256.finish_into(h: Sha3_256, mut out: [u8]) requires !h.inner.wiped && out.len == SHA3_256_LEN
fn std.crypto.Sha3_256.finish_into_wipe(mut h: Sha3_256, mut out: [u8]) requires !h.inner.wiped && out.len >= SHA3_256_LEN
fn std.crypto.Sha3_256.finish(mut h: Sha3_256) -> [u8; 32] requires !h.inner.wiped
impl std.crypto.Wipe for std.crypto.Sha3_256
struct std.crypto.Sha3_384 { .. }
fn std.crypto.Sha3_384.new() -> Sha3_384
fn std.crypto.Sha3_384.is_wiped(h: Sha3_384) -> bool
fn std.crypto.Sha3_384.update(mut h: Sha3_384, data: [u8]) requires !h.inner.wiped
fn std.crypto.Sha3_384.fork(h: Sha3_384) -> Sha3_384 requires !h.inner.wiped
fn std.crypto.Sha3_384.wipe(mut h: Sha3_384)
fn std.crypto.Sha3_384.finish_into(h: Sha3_384, mut out: [u8]) requires !h.inner.wiped && out.len == SHA3_384_LEN
fn std.crypto.Sha3_384.finish_into_wipe(mut h: Sha3_384, mut out: [u8]) requires !h.inner.wiped && out.len >= SHA3_384_LEN
fn std.crypto.Sha3_384.finish(mut h: Sha3_384) -> [u8; 48] requires !h.inner.wiped
impl std.crypto.Wipe for std.crypto.Sha3_384
struct std.crypto.Sha3_512 { .. }
fn std.crypto.Sha3_512.new() -> Sha3_512
fn std.crypto.Sha3_512.is_wiped(h: Sha3_512) -> bool
fn std.crypto.Sha3_512.update(mut h: Sha3_512, data: [u8]) requires !h.inner.wiped
fn std.crypto.Sha3_512.fork(h: Sha3_512) -> Sha3_512 requires !h.inner.wiped
fn std.crypto.Sha3_512.wipe(mut h: Sha3_512)
fn std.crypto.Sha3_512.finish_into(h: Sha3_512, mut out: [u8]) requires !h.inner.wiped && out.len == SHA3_512_LEN
fn std.crypto.Sha3_512.finish_into_wipe(mut h: Sha3_512, mut out: [u8]) requires !h.inner.wiped && out.len >= SHA3_512_LEN
fn std.crypto.Sha3_512.finish(mut h: Sha3_512) -> [u8; 64] requires !h.inner.wiped
impl std.crypto.Wipe for std.crypto.Sha3_512
struct std.crypto.Shake128 { .. }
fn std.crypto.Shake128.new() -> Shake128
fn std.crypto.Shake128.is_wiped(h: Shake128) -> bool
fn std.crypto.Shake128.is_squeezing(h: Shake128) -> bool
fn std.crypto.Shake128.update(mut h: Shake128, data: [u8]) requires !h.inner.wiped && !h.inner.squeezing
fn std.crypto.Shake128.squeeze(mut h: Shake128, mut out: [u8]) requires !h.inner.wiped
fn std.crypto.Shake128.fork(h: Shake128) -> Shake128 requires !h.inner.wiped
fn std.crypto.Shake128.wipe(mut h: Shake128)
fn std.crypto.Shake128.finish_into(h: Shake128, mut out: [u8]) requires !h.inner.wiped
fn std.crypto.Shake128.finish_into_wipe(mut h: Shake128, mut out: [u8]) requires !h.inner.wiped
impl std.crypto.Wipe for std.crypto.Shake128
struct std.crypto.Shake256 { .. }
fn std.crypto.Shake256.new() -> Shake256
fn std.crypto.Shake256.is_wiped(h: Shake256) -> bool
fn std.crypto.Shake256.is_squeezing(h: Shake256) -> bool
fn std.crypto.Shake256.update(mut h: Shake256, data: [u8]) requires !h.inner.wiped && !h.inner.squeezing
fn std.crypto.Shake256.squeeze(mut h: Shake256, mut out: [u8]) requires !h.inner.wiped
fn std.crypto.Shake256.fork(h: Shake256) -> Shake256 requires !h.inner.wiped
fn std.crypto.Shake256.wipe(mut h: Shake256)
fn std.crypto.Shake256.finish_into(h: Shake256, mut out: [u8]) requires !h.inner.wiped
fn std.crypto.Shake256.finish_into_wipe(mut h: Shake256, mut out: [u8]) requires !h.inner.wiped
impl std.crypto.Wipe for std.crypto.Shake256
struct std.crypto.Keccak256 { .. }
fn std.crypto.Keccak256.new() -> Keccak256
fn std.crypto.Keccak256.is_wiped(h: Keccak256) -> bool
fn std.crypto.Keccak256.update(mut h: Keccak256, data: [u8]) requires !h.inner.wiped
fn std.crypto.Keccak256.fork(h: Keccak256) -> Keccak256 requires !h.inner.wiped
fn std.crypto.Keccak256.wipe(mut h: Keccak256)
fn std.crypto.Keccak256.finish_into(h: Keccak256, mut out: [u8]) requires !h.inner.wiped && out.len == KECCAK256_LEN
fn std.crypto.Keccak256.finish_into_wipe(mut h: Keccak256, mut out: [u8]) requires !h.inner.wiped && out.len >= KECCAK256_LEN
fn std.crypto.Keccak256.finish(mut h: Keccak256) -> [u8; 32] requires !h.inner.wiped
impl std.crypto.Wipe for std.crypto.Keccak256
fn std.crypto.sha3_224_into(data: [u8], mut out: [u8]) requires out.len == SHA3_224_LEN
fn std.crypto.sha3_224(data: [u8]) -> [u8; 28]
fn std.crypto.sha3_256_into(data: [u8], mut out: [u8]) requires out.len == SHA3_256_LEN
fn std.crypto.sha3_256(data: [u8]) -> [u8; 32]
fn std.crypto.sha3_384_into(data: [u8], mut out: [u8]) requires out.len == SHA3_384_LEN
fn std.crypto.sha3_384(data: [u8]) -> [u8; 48]
fn std.crypto.sha3_512_into(data: [u8], mut out: [u8]) requires out.len == SHA3_512_LEN
fn std.crypto.sha3_512(data: [u8]) -> [u8; 64]
fn std.crypto.shake128_into(data: [u8], mut out: [u8])
fn std.crypto.shake256_into(data: [u8], mut out: [u8])
fn std.crypto.shake128(data: [u8], out_len: u64) -> Vec<u8>
fn std.crypto.shake256(data: [u8], out_len: u64) -> Vec<u8>
fn std.crypto.keccak256_into(data: [u8], mut out: [u8]) requires out.len == KECCAK256_LEN
fn std.crypto.keccak256(data: [u8]) -> [u8; 32]
struct std.crypto.Sha512 { .. }
struct std.crypto.Sha384 { .. }
fn std.crypto.Sha512.new() -> Sha512
fn std.crypto.Sha384.new() -> Sha384
fn std.crypto.Sha384.update(mut h: Sha384, data: [u8]) requires !h.inner.wiped
fn std.crypto.Sha384.wipe(mut h: Sha384)
fn std.crypto.Sha384.reset(mut h: Sha384)
fn std.crypto.Sha384.is_wiped(h: Sha384) -> bool
fn std.crypto.Sha512.update(mut h: Sha512, data: [u8]) requires !h.wiped
fn std.crypto.Sha512.wipe(mut h: Sha512)
fn std.crypto.Sha512.reset(mut h: Sha512)
fn std.crypto.Sha512.is_wiped(h: Sha512) -> bool
fn std.crypto.Sha512.finish_into_wipe(mut h: Sha512, mut out: [u8]) requires !h.wiped && out.len >= 64
fn std.crypto.Sha384.finish_into_wipe(mut h: Sha384, mut out: [u8]) requires !h.inner.wiped && out.len >= 48
fn std.crypto.Sha512.finish_into(h: Sha512, mut out: [u8]) requires !h.wiped && out.len == 64
fn std.crypto.Sha384.finish_into(h: Sha384, mut out: [u8]) requires !h.inner.wiped && out.len == 48
fn std.crypto.Sha512.finish(mut h: Sha512) -> [u8; 64] requires !h.wiped
fn std.crypto.Sha384.finish(mut h: Sha384) -> [u8; 48] requires !h.inner.wiped
fn std.crypto.sha512_into(data: [u8], mut out: [u8]) requires out.len == 64
fn std.crypto.sha384_into(data: [u8], mut out: [u8]) requires out.len == 48
fn std.crypto.sha384(data: [u8]) -> [u8; 48]
fn std.crypto.sha512(data: [u8]) -> [u8; 64]
struct std.crypto.SipKey { priv k0: u64, priv k1: u64 }
impl std.crypto.Wipe for std.crypto.SipKey
fn std.crypto.SipKey.from_bytes(key: [u8; 16]) -> SipKey
fn std.crypto.SipKey.random() -> SipKey needs { std.sys.Random } fails { std.os.Errno }
fn std.crypto.SipKey.hash13(k: SipKey, data: [u8]) -> u64
fn std.crypto.SipKey.hash13_le(k: SipKey, v: u64, n: u64) -> u64 requires n <= 8
fn std.crypto.SipKey.hash24(k: SipKey, data: [u8]) -> u64
fn std.crypto.siphash13(k0: u64, k1: u64, data: [u8]) -> u64
fn std.crypto.siphash24(k0: u64, k1: u64, data: [u8]) -> u64
const std.crypto.X25519_KEY_LEN: u64 = 32
enum std.crypto.X25519Error { LowOrderPoint }
fn std.crypto.x25519(k: [u8; 32], u: [u8; 32]) -> [u8; 32]
fn std.crypto.x25519_public(k: [u8; 32]) -> [u8; 32]
fn std.crypto.x25519_shared_into(k: [u8; 32], peer: [u8; 32], mut out: [u8]) fails { X25519Error } requires out.len == X25519_KEY_LEN
fn std.crypto.x25519_shared(k: [u8; 32], peer: [u8; 32]) -> [u8; 32] fails { X25519Error }
const std.draw.MAX_DEPTH: u64 = 8u64
const std.draw.MAX_STR_SCALARS: u64 = 32
const std.draw.MAX_VEC_LEN: u64 = 16u64
fn std.draw.pick_tag(mut tape: std.Tape, total: u64, base: u64) -> u64 requires total >= 1
fn std.draw.ascii_str(mut tape: std.Tape, max: u64) -> str
fn std.draw.utf8_str(mut tape: std.Tape, max: u64) -> str
fn std.draw.vec_of<T>(mut tape: std.Tape, max: u64, elem: (mut std.Tape) -> T from {}) -> Vec<T>
fn std.draw.bytes(mut tape: std.Tape, max: u64) -> Vec<u8>
fn std.draw.bytes_biased(mut tape: std.Tape, max: u64, palette: [u8], pct: u64) -> Vec<u8> requires pct <= 100u64
fn std.draw.signed_i64(mut tape: std.Tape) -> i64
trait std.Draw
fn std.Draw.draw(mut tape: std.Tape) -> Self from {}
fn std.Tape.draw<T: std.Draw>(mut t: std.Tape) -> T
fn std.Tape.bytes(mut t: std.Tape, max: u64) -> Vec<u8>
fn std.Tape.ascii(mut t: std.Tape, max: u64) -> str
fn std.Tape.utf8(mut t: std.Tape, max: u64) -> str
fn std.Tape.vec<T>(mut t: std.Tape, max: u64, elem: (mut std.Tape) -> T from {}) -> Vec<T>
impl std.Draw for ()
impl std.Draw for bool
impl std.Draw for u8
impl std.Draw for u16
impl std.Draw for u32
impl std.Draw for u64
impl std.Draw for i8
impl std.Draw for i16
impl std.Draw for i32
impl std.Draw for i64
impl std.Draw for f16
impl std.Draw for f32
impl std.Draw for f64
impl std.Draw for std.text.Ascii
impl std.Draw for std.text.Char
impl std.Draw for str
impl std.Draw for std.time.Duration
impl<T: Draw> std.Draw for Option<T>
impl<T: Draw, E: Draw> std.Draw for std.Result<T, E>
impl<T: Draw> std.Draw for Vec<T>
impl<T: Draw> std.Draw for buf<T>
impl std.Draw for std.bytes.Bytes
impl<K: Draw + std.Eq + std.Hash, V: Draw> std.Draw for std.Map<K, V>
impl<T: Draw + std.Eq + std.Hash> std.Draw for std.Set<T>
impl<T: Draw> std.Draw for [T; 0]
impl<T: Draw> std.Draw for [T; 1]
impl<T: Draw> std.Draw for [T; 2]
impl<T: Draw> std.Draw for [T; 3]
impl<T: Draw> std.Draw for [T; 4]
impl<T: Draw> std.Draw for [T; 8]
impl<T: Draw> std.Draw for [T; 16]
impl<T: Draw> std.Draw for [T; 24]
impl<T: Draw> std.Draw for [T; 32]
impl<A: Draw, B: Draw> std.Draw for (A, B)
impl<A: Draw, B: Draw, C: Draw> std.Draw for (A, B, C)
impl<A: Draw, B: Draw, C: Draw, D: Draw> std.Draw for (A, B, C, D)
fn std.draw.derive_draw(s: std.meta.Schema) -> std.meta.DerivePlan
enum std.enc.Base64 { Standard, StandardNoPad, Url, UrlNoPad }
enum std.enc.Base64Mode { Strict, Lenient }
enum std.enc.Base32 { Standard, StandardNoPad, Hex, HexNoPad }
enum std.enc.PercentSet { Component, Path, Query, Form }
enum std.enc.Case { Lower, Upper }
const std.enc.HEX_VALUES: [u8; 256]
fn std.enc.hex_digit_in(v: u64, case: std.enc.Case) -> u8
fn std.enc.hex_digit_lower(v: u64) -> u8
fn std.enc.hex_digit_upper(v: u64) -> u8
fn std.enc.hex_nibble(b: u8) -> std.Option<u8>
fn std.enc.push_percent_decode_lossy(mut text: str, s: str)
fn std.enc.push_percent_decode_form_lossy(mut text: str, s: str)
fn std.enc.base32_encoded_len(len: u64, alphabet: std.enc.Base32) -> u64
fn std.enc.base32_encode_into(bytes: [u8], alphabet: std.enc.Base32, mut out: [u8]) -> u64 requires out.len >= std.enc.base32_encoded_len(bytes.len, alphabet)
fn std.enc.push_base32(mut s: str, bytes: [u8], len: u64, alphabet: std.enc.Base32) requires len <= bytes.len
fn std.enc.base32_str(bs: [u8], alphabet: std.enc.Base32) -> str
fn std.enc.base32_decode_into(s: [u8], alphabet: std.enc.Base32, mut out: [u8]) -> u64 fails { std.Malformed }
fn std.enc.base32_decode(s: [u8], alphabet: std.enc.Base32, mut out: buf<u8>) -> u64 fails { std.Malformed }
fn std.enc.base32_decode_vec(s: [u8], alphabet: std.enc.Base32) -> Vec<u8> fails { std.Malformed }
fn std.enc.base64_encoded_len(len: u64, alphabet: std.enc.Base64) -> u64
fn std.enc.base64_encode_into(bytes: [u8], alphabet: std.enc.Base64, mut out: [u8]) -> u64 requires out.len >= std.enc.base64_encoded_len(bytes.len, alphabet)
fn std.enc.push_base64(mut s: str, bytes: [u8], len: u64, alphabet: std.enc.Base64) requires len <= bytes.len
fn std.enc.base64_str(bs: [u8], alphabet: std.enc.Base64) -> str
fn std.enc.base64_decode_into(s: [u8], alphabet: std.enc.Base64, mut out: [u8]) -> u64 fails { std.Malformed }
fn std.enc.base64_decode_with(s: [u8], alphabet: std.enc.Base64, mode: std.enc.Base64Mode, mut out: buf<u8>,) -> u64 fails { std.Malformed }
fn std.enc.base64_decode(s: [u8], alphabet: std.enc.Base64, mut out: buf<u8>) -> u64 fails { std.Malformed }
fn std.enc.base64_decode_vec_with(s: [u8], alphabet: std.enc.Base64, mode: std.enc.Base64Mode,) -> Vec<u8> fails { std.Malformed }
fn std.enc.base64_decode_vec(s: [u8], alphabet: std.enc.Base64) -> Vec<u8> fails { std.Malformed }
fn std.enc.push_hex_in(mut s: str, bytes: [u8], len: u64, case: std.enc.Case) requires len <= bytes.len
fn std.enc.push_hex(mut s: str, bytes: [u8], len: u64) requires len <= bytes.len
fn std.enc.hex_str_in(bs: [u8], case: std.enc.Case) -> str
fn std.enc.hex_str(bs: [u8]) -> str
fn std.enc.hex_32(bytes: [u8; 32]) -> str
fn std.enc.hex_decode(s: str, mut out: [u8]) -> u64 fails { std.Malformed }
fn std.enc.hex_decode_vec(s: str) -> Vec<u8> fails { std.Malformed }
fn std.enc.is_lower_hex_byte(b: u8) -> bool
fn std.enc.is_lower_hex(s: str) -> bool
fn std.enc.push_percent_bytes(mut s: str, bytes: [u8], set: std.enc.PercentSet)
fn std.enc.push_percent(mut s: str, x: str, set: std.enc.PercentSet)
fn std.enc.percent_decode_into(s: [u8], mut out: [u8]) -> u64 fails { std.Malformed }
fn std.enc.percent_decode_form_into(s: [u8], mut out: [u8]) -> u64 fails { std.Malformed }
fn std.enc.percent_decode_bytes(s: [u8]) -> Vec<u8> fails { std.Malformed }
fn std.enc.percent_decode_form_bytes(s: [u8]) -> Vec<u8> fails { std.Malformed }
fn std.enc.push_percent_decode(mut text: str, s: str) fails { std.Malformed }
fn std.enc.push_percent_decode_form(mut text: str, s: str) fails { std.Malformed }
struct std.ffi.CFn<F> { priv addr: u64 }
fn std.ffi.CFn.raw<F>(c: CFn<F>) -> u64
fn std.ffi.CFn.is_null<F>(c: CFn<F>) -> bool
fn std.ffi.CFn.null<F>() -> CFn<F>
fn std.ffi.CFn.from_raw<F>(addr: u64) -> CFn<F> needs { std.Unsafe }
const std.ffi.CSTR_STACK_MAX: u64 = 255
enum std.ffi.CStr { priv Raw { addr: u64 } }
fn std.ffi.CStr.as_ptr(c: CStr) -> u64
fn std.ffi.CStr.len(c: CStr) -> u64
fn std.ffi.CStr.to_str(c: CStr) -> str fails { std.Malformed }
fn std.ffi.CStr.from_str(s: str) -> CStr needs { std.mem.Arena } fails { std.Malformed }
fn std.ffi.CStr.from_bytes(bytes: [u8]) -> CStr needs { std.mem.Arena } fails { std.Malformed }
fn std.ffi.cstr_static(s: str) -> CStr
struct std.ffi.Ctx { priv ffi_ctx: u64 }
fn std.ffi.Ctx.null() -> Ctx
fn std.ffi.Ctx.as_ptr(c: Ctx) -> u64
struct std.ffi.Ptr<T> { priv addr: u64 }
struct std.ffi.MutPtr<T> { priv addr: u64 }
fn std.ffi.Ptr.null<T>() -> Ptr<T>
fn std.ffi.MutPtr.null<T>() -> MutPtr<T>
fn std.ffi.Ptr.is_null<T>(p: Ptr<T>) -> bool
fn std.ffi.MutPtr.is_null<T>(p: MutPtr<T>) -> bool
fn std.ffi.Ptr.raw<T>(p: Ptr<T>) -> u64
fn std.ffi.MutPtr.raw<T>(p: MutPtr<T>) -> u64
fn std.ffi.Ptr.as_const<T>(p: MutPtr<T>) -> Ptr<T>
fn std.ffi.Ptr.from_raw<T>(addr: u64) -> Ptr<T> needs { std.Unsafe }
fn std.ffi.MutPtr.from_raw<T>(addr: u64) -> MutPtr<T> needs { std.Unsafe }
fn std.ffi.Ptr.read<T: std.Copy>(p: Ptr<T>) -> T needs { std.Unsafe }
fn std.ffi.MutPtr.read<T: std.Copy>(p: MutPtr<T>) -> T needs { std.Unsafe }
fn std.ffi.MutPtr.write<T: std.Copy>(p: MutPtr<T>, move value: T) needs { std.Unsafe }
fn std.ffi.Ptr.add<T>(p: Ptr<T>, n: u64) -> Ptr<T> needs { std.Unsafe }
fn std.ffi.MutPtr.add<T>(p: MutPtr<T>, n: u64) -> MutPtr<T> needs { std.Unsafe }
fn std.ffi.Ptr.byte_add<T>(p: Ptr<T>, n: u64) -> Ptr<T> needs { std.Unsafe }
fn std.ffi.MutPtr.byte_add<T>(p: MutPtr<T>, n: u64) -> MutPtr<T> needs { std.Unsafe }
fn std.ffi.Ptr.read_at<T: std.Copy>(p: Ptr<T>, i: u64) -> T needs { std.Unsafe }
fn std.ffi.MutPtr.read_at<T: std.Copy>(p: MutPtr<T>, i: u64) -> T needs { std.Unsafe }
fn std.ffi.MutPtr.write_at<T: std.Copy>(p: MutPtr<T>, i: u64, move value: T) needs { std.Unsafe }
struct std.ffi.TextSpan { off: u32, len: u32 }
struct std.ffi.StringPool { .. }
fn std.ffi.StringPool.new() -> StringPool
fn std.ffi.StringPool.with_capacity(cap: u64) -> StringPool
fn std.ffi.StringPool.len(p: StringPool) -> u64
fn std.ffi.StringPool.capacity(p: StringPool) -> u64
fn std.ffi.StringPool.clear(mut p: StringPool)
fn std.ffi.StringPool.view_of(p: StringPool) -> [u8]
fn std.ffi.StringPool.push(mut p: StringPool, s: str) -> TextSpan
fn std.ffi.StringPool.check_tail(p: StringPool, old_len: u64) fails { std.Malformed }
fn std.ffi.StringPool.validate_tail(p: StringPool, old_len: u64)
fn std.ffi.StringPool.get(p: StringPool, span: TextSpan) -> str
struct std.ffi.CLong { priv bits: i64 }
fn std.ffi.CLong.from_i64(v: i64) -> CLong
fn std.ffi.CLong.to_i64(c: CLong) -> i64
struct std.ffi.CULong { priv bits: i64 }
fn std.ffi.CULong.from_u64(v: u64) -> CULong
fn std.ffi.CULong.to_u64(c: CULong) -> u64
struct std.ffi.CSize { priv bits: i64 }
fn std.ffi.CSize.from_u64(v: u64) -> CSize
fn std.ffi.CSize.to_u64(c: CSize) -> u64
struct std.ffi.CSsize { priv bits: i64 }
fn std.ffi.CSsize.from_i64(v: i64) -> CSsize
fn std.ffi.CSsize.to_i64(c: CSsize) -> i64
struct std.ffi.CNfds { priv bits: i64 }
fn std.ffi.CNfds.from_u64(v: u64) -> CNfds
fn std.ffi.CNfds.to_u64(c: CNfds) -> u64
struct std.ffi.COff { priv bits: i64 }
fn std.ffi.COff.from_i64(v: i64) -> COff
fn std.ffi.COff.to_i64(c: COff) -> i64
fn std.fs_ops.ensure_parent(path: str) needs { std.os.Libc } fails { std.os.Errno }
fn std.fs_ops.write_atomic(path: str, bytes: [u8]) needs { std.os.Libc } fails { std.os.Errno }
struct std.fs_ops.WalkEntry { path: str, is_dir: bool, depth: u32 }
struct std.fs_ops.WalkReport { entries: Vec<std.fs_ops.WalkEntry>, skipped: Vec<str> }
fn std.fs_ops.walk_dir(root: str) -> Vec<std.fs_ops.WalkEntry> needs { std.sys.Fs } fails { std.sys.IoError }
fn std.fs_ops.walk_dir_report(root: str) -> std.fs_ops.WalkReport needs { std.sys.Fs } fails { std.sys.IoError }
linear struct std.fs_ops.TempFile { .. }
fn std.fs_ops.TempFile.create(prefix: str) -> std.fs_ops.TempFile needs { std.sys.Env, std.sys.Fs } fails { std.sys.IoError }
fn std.fs_ops.TempFile.path(t: std.fs_ops.TempFile) -> str
fn std.fs_ops.TempFile.write_all(t: std.fs_ops.TempFile, bytes: [u8]) needs { std.sys.Fs } fails { std.sys.IoError }
fn std.fs_ops.TempFile.close(move t: std.fs_ops.TempFile) needs { std.sys.Fs } fails { std.sys.IoError }
fn std.fs_ops.TempFile.remove(move t: std.fs_ops.TempFile) needs { std.sys.Fs }
struct std.gen.SometimesEvent { label: str, hit: bool }
struct std.gen.State { tape: std.Tape, events: Vec<std.gen.SometimesEvent> = [] }
service std.Gen
fn std.Gen.take_tape() -> (std.Tape, u64)
fn std.Gen.put_tape(move tape: std.Tape, token: u64)
fn std.Gen.sometimes(label: str, cond: bool)
linear struct std.gen.Handle { .. }
fn std.gen.open(move state: std.gen.State) -> std.gen.Handle
fn std.gen.open_from(mut tape: std.Tape) -> std.gen.Handle
fn std.gen.close_into(move handle: std.gen.Handle, mut tape: std.Tape) -> Vec<std.gen.SometimesEvent>
fn std.gen.close(move handle: std.gen.Handle) -> std.gen.State
layer std.Gen.Memory(handle: std.gen.Handle): std.Gen
fn std.gen.record_sometimes(mut events: Vec<std.gen.SometimesEvent>, label: str, cond: bool)
fn std.Gen.any<T: std.Draw>() -> T needs { std.Gen }
fn std.Gen.bool() -> bool needs { std.Gen }
fn std.Gen.below(n: u64) -> u64 needs { std.Gen } requires n >= 1
fn std.Gen.range(lo: u64, hi: u64) -> u64 needs { std.Gen } requires lo <= hi
fn std.Gen.range_i64(lo: i64, hi: i64) -> i64 needs { std.Gen } requires lo <= hi
fn std.Gen.bytes(max: u64) -> Vec<u8> needs { std.Gen }
fn std.Gen.one_of<T>(xs: [T]) -> view T from { xs } needs { std.Gen } requires xs.len() >= 1
fn std.Gen.cursor() -> u64 needs { std.Gen }
fn std.Gen.mark(len_slot: u64, start: u64) needs { std.Gen }
fn std.Gen.reject() needs { std.Gen }
fn std.Gen.is_rejected() -> bool needs { std.Gen }
fn std.Gen.show<T: std.Show>(name: str, value: T) needs { std.Gen }
fn std.Gen.from<T>(draw: (mut std.Tape) -> T from {} fails E) -> T needs { std.Gen } fails E
fn std.Gen.vec<T>(max: u64, elem: () -> T fails E) -> Vec<T> needs { std.Gen } fails E
fn std.Gen.repeat(max: u64, each: u64 -> () fails E) needs { std.Gen } fails E
fn std.gen.ascii(max: u64) -> str needs { std.Gen }
fn std.gen.utf8(max: u64) -> str needs { std.Gen }
fn std.gen.bytes_biased(max: u64, palette: [u8], pct: u64) -> Vec<u8> needs { std.Gen } requires pct <= 100u64
const std.hash.BLAKE3_CHUNK_LEN: u64 = 1_024
struct std.hash.Blake3 { .. }
fn std.hash.Blake3.new() -> std.hash.Blake3
fn std.hash.Blake3.keyed(key: [u8; 32]) -> std.hash.Blake3
fn std.hash.derive_key_cv_short(context: [u8]) -> [u32; 8] requires context.len <= BLOCK_LEN
fn std.hash.derive_key_cv(context: [u8]) -> [u32; 8]
fn std.hash.Blake3.derive_key(context: str) -> std.hash.Blake3
fn std.hash.Blake3.derive_key_from_cv(cv: [u32; 8]) -> std.hash.Blake3
fn std.hash.Blake3.reset(mut h: std.hash.Blake3)
fn std.hash.Blake3.volatile_zero(mut h: std.hash.Blake3)
fn std.hash.Blake3.push_subtree_cv(mut h: std.hash.Blake3, cv: [u32; 8], shift: u64) requires h.blocks == 0 && h.block_len == 0 && shift < 54 && (h.chunks & ((1u64 << shift) - 1u64)) == 0 && h.chunks < (1u64 << 54) - (1u64 << shift)
fn std.hash.Blake3.update(mut h: std.hash.Blake3, bytes: [u8])
fn std.hash.Blake3.finish(h: std.hash.Blake3) -> [u8; 32]
fn std.hash.Blake3.finish_into(h: std.hash.Blake3, mut out: [u8])
fn std.hash.blake3_chunk_cv(bytes: [u8], counter: u64) -> [u32; 8] requires bytes.len <= BLAKE3_CHUNK_LEN
fn std.hash.blake3_subtree_cv(bytes: [u8], counter: u64) -> [u32; 8] requires bytes.len >= BLAKE3_CHUNK_LEN && (bytes.len & (BLAKE3_CHUNK_LEN - 1u64)) == 0u64 && ((bytes.len >> 10u64) & ((bytes.len >> 10u64) - 1u64)) == 0u64 && (counter & ((bytes.len >> 10u64) - 1u64)) == 0u64
fn std.hash.blake3_parent_cv(left: [u32; 8], right: [u32; 8]) -> [u32; 8]
fn std.hash.blake3_parent_root(left: [u32; 8], right: [u32; 8]) -> [u8; 32]
fn std.hash.blake3(bytes: [u8]) -> [u8; 32]
fn std.hash.blake3_keyed(key: [u8; 32], bytes: [u8]) -> [u8; 32]
fn std.hash.blake3_tag(key: [u32; 8], a: u64, b: u64, c: u64, e: u64) -> (u64, u64)
fn std.hash.blake3_derive_key(context: str, material: [u8]) -> [u8; 32]
struct std.hash.Xxh64 { .. }
fn std.hash.Xxh64.new(seed: u64) -> std.hash.Xxh64
fn std.hash.Xxh64.update(mut h: std.hash.Xxh64, data: [u8])
fn std.hash.Xxh64.finish(h: std.hash.Xxh64) -> u64
fn std.hash.xxh64(data: [u8], seed: u64) -> u64
fn std.hash.crc32c(d: [u8]) -> u32
fn std.hash.crc32c_from(crc: u32, d: [u8]) -> u32
fn std.hash.fnv1a(d: [u8]) -> u64
fn std.hash.fnv1a_from(start: u64, d: [u8]) -> u64
const std.hash.FNV32_BASIS: u32 = 2166136261u32
const std.hash.FNV32_PRIME: u32 = 16777619u32
fn std.hash.fnv1a32(d: [u8]) -> u32
fn std.hash.fnv1a32_from(start: u32, d: [u8]) -> u32
fn std.hash.mix64(x: u64) -> u64
fn std.hash.crc32(d: [u8]) -> u32
fn std.hash.crc32_from(crc: u32, d: [u8]) -> u32
fn std.crc32_ieee_update(crc: u32, d: [u8]) -> u32 = @intrinsic("crc32_ieee_update")
fn std.hash.crc32_tables_from(crc: u32, d: [u8]) -> u32
trait std.hash.Hasher
fn std.hash.Hasher.update(mut h: Self, bytes: [u8])
fn std.hash.Hasher.finish(h: Self) -> u64
struct std.hash.Fnv64 { h: u64 }
fn std.hash.Fnv64.new() -> std.hash.Fnv64
fn std.hash.Fnv64.update(mut h: std.hash.Fnv64, bytes: [u8])
fn std.hash.Fnv64.finish(h: std.hash.Fnv64) -> u64
impl std.hash.Hasher for std.hash.Fnv64
fn std.hash.wymix(a: u64, b: u64) -> u64
struct std.hash.WyHash { acc: u64, word: u64, n: u64, len: u64 }
fn std.hash.WyHash.new(seed: u64) -> std.hash.WyHash
fn std.hash.WyHash.update(mut h: std.hash.WyHash, bytes: [u8])
fn std.hash.WyHash.finish(h: std.hash.WyHash) -> u64
impl std.hash.Hasher for std.hash.WyHash
fn std.hash.wyhash(bytes: [u8], seed: u64) -> u64
struct std.Reverse<T> { value: T }
fn std.Reverse.new<T>(move value: T) -> std.Reverse<T>
fn std.Reverse.into_inner<T>(move r: std.Reverse<T>) -> T
impl<T: Ord> Ord for std.Reverse<T>
struct std.BinaryHeap<T> { .. }
fn std.BinaryHeap.new<T>() -> std.BinaryHeap<T>
fn std.BinaryHeap.with_capacity<T>(n: u64) -> std.BinaryHeap<T>
fn std.BinaryHeap.from_vec<T: Ord>(move xs: Vec<T>) -> std.BinaryHeap<T>
fn std.BinaryHeap.len<T>(h: std.BinaryHeap<T>) -> u64
fn std.BinaryHeap.is_empty<T>(h: std.BinaryHeap<T>) -> bool
fn std.BinaryHeap.capacity<T>(h: std.BinaryHeap<T>) -> u64
fn std.BinaryHeap.peek_view<T>(h: std.BinaryHeap<T>) -> Option<view T>
fn std.BinaryHeap.peek_cloned<T: Clone>(h: std.BinaryHeap<T>) -> Option<T>
fn std.BinaryHeap.push<T: Ord>(mut h: std.BinaryHeap<T>, move x: T)
fn std.BinaryHeap.pop<T: Ord>(mut h: std.BinaryHeap<T>) -> Option<T>
fn std.BinaryHeap.replace_top<T: Ord>(mut h: std.BinaryHeap<T>, move x: T) -> Option<T>
fn std.BinaryHeap.clear<T>(mut h: std.BinaryHeap<T>)
fn std.BinaryHeap.into_sorted_vec<T: Ord>(move h: std.BinaryHeap<T>) -> Vec<T>
fn std.BinaryHeap.into_vec<T>(move h: std.BinaryHeap<T>) -> Vec<T>
impl<T> Default for std.BinaryHeap<T>
const std.hot.TLS_HELD_HOT_LEASE: u64 = 264u64
const std.hot.TLS_HOT_LEASE_UNWIND_ABI: u64 = 272u64
const std.hot.HOT_LEASE_UNWIND_ABI: u64 = 1u64
const std.hot.HOT_LEASE_NODE_PREV: u64 = 0u64
const std.hot.HOT_LEASE_NODE_ENTRY: u64 = 8u64
const std.hot.HOT_LEASE_NODE_EXPECTED: u64 = 16u64
const std.hot.HOT_LEASE_NODE_TAKEN: u64 = 24u64
const std.hot.HOT_LEASE_NODE_DEPTH: u64 = 32u64
const std.hot.HOT_LEASE_NODE_BYTES: u64 = 40u64
const std.hot.HOT_SLOT_OWNER_OFF: u64 = 40u64
const std.hot.HOT_LEASE_UNWIND_SKIP: u64 = 0xFFFF_FFFF_FFFF_FFFFu64
fn std.hot.box_new<T: std.Storable>(move value: T) -> u64
fn std.hot.try_box_new<T: std.Storable + ?Discard>(move value: T) -> Result<u64, T>
fn std.hot.box_new_shared<T: std.Portable + std.Storable>(move value: T) -> u64
fn std.hot.try_box_new_shared<T: std.Portable + std.Storable + ?Discard>(move value: T) -> Result<u64, T>
fn std.hot.try_box_new_shared_with_key<T: std.Portable + std.Storable + ?Discard>(move value: T, key: BoxKey<T>) -> Result<u64, T>
fn std.hot.box_take<T: std.Storable + ?Discard>(raw: u64) -> T
fn std.hot.box_put<T: std.Storable + ?Discard>(raw: u64, move value: T)
fn std.hot.try_box_take<T: std.Storable + ?Discard>(raw: u64) -> Option<T>
fn std.hot.try_box_put<T: std.Storable + ?Discard>(raw: u64, move value: T) -> Option<T>
enum std.hot.BoxClaim<T> { Claimed { value: T }, Invalid, Busy }
fn std.hot.try_box_claim<T: std.Storable + ?Discard>(raw: u64) -> BoxClaim<T>
struct std.hot.BoxKey<T> { .. }
fn std.hot.box_key<T: std.Storable + ?Discard>() -> BoxKey<T>
linear struct std.hot.BoxTicket<T> { priv _: std.Pinned, .. }
linear struct std.hot.BoxLease<T> { priv _: std.Pinned, .. }
fn std.hot.try_box_ticket<T: std.Storable + ?Discard>(raw: u64, key: BoxKey<T>) -> BoxClaim<BoxTicket<T>>
fn std.hot.box_open<T: std.Storable + ?Discard>(move ticket: BoxTicket<T>) -> (BoxLease<T>, T)
fn std.hot.try_box_lease<T: std.Storable + ?Discard>(raw: u64, key: BoxKey<T>) -> BoxClaim<(BoxLease<T>, T)>
fn std.hot.box_restore<T: std.Storable + ?Discard>(move lease: BoxLease<T>, move value: T)
fn std.hot.box_retire<T: std.Storable + ?Discard>(move lease: BoxLease<T>)
fn std.hot.box_retire_wipe<T: std.Storable + ?Discard>(move lease: BoxLease<T>)
fn std.hot.with_box<T: std.Storable + ?Discard, R: ?Discard>(raw: u64, f: T -> R from { f }) -> R
fn std.hot.with_box_mut<T: std.Storable + ?Discard, R: ?Discard>(raw: u64, f: (mut T) -> R from { f }) -> R
fn std.hot.try_with_box<T: std.Storable + ?Discard, R: ?Discard>(raw: u64, f: T -> R from { f }) -> Option<R>
fn std.hot.try_with_box_mut<T: std.Storable + ?Discard, R: ?Discard>(raw: u64, f: (mut T) -> R from { f }) -> Option<R>
fn std.hot.box_into_inner<T: std.Storable + ?Discard>(raw: u64) -> T
fn std.hot.try_box_into_inner<T: std.Storable + ?Discard>(raw: u64) -> Option<T>
fn std.hot.box_drop<T: std.Storable>(raw: u64)
fn std.hot.try_box_drop<T: std.Storable>(raw: u64) -> bool
struct std.hot.FnToken<F> { .. }
fn std.hot.FnToken.of<F>(qualified: str) -> FnToken<F>
fn std.hot.FnToken.hex<F>(t: FnToken<F>) -> str
const std.io.DEFAULT_MAX_LINE_BYTES: u64 = 1_048_576
const std.io.DEFAULT_BUFFER_BYTES: u64 = 8_192
struct std.io.Options { max_line_bytes: u64 = std.io.DEFAULT_MAX_LINE_BYTES, buffer_bytes: u64 = std.io.DEFAULT_BUFFER_BYTES }
fn std.io.Options.default() -> std.io.Options
fn std.io.Options.bounded(max_line_bytes: u64) -> std.io.Options
struct std.io.TooLong { max: u64 }
enum std.io.LineRead { Line { bytes: Vec<u8> }, NeedMore, Eof }
enum std.io.TransformStatus { Done, DestinationTooSmall, NeedMoreInput, InvalidInput }
struct std.io.TransformStep { status: std.io.TransformStatus, read: u64, written: u64 }
fn std.io.TransformStep.done(read: u64, written: u64) -> std.io.TransformStep
fn std.io.TransformStep.destination_too_small(read: u64, written: u64) -> std.io.TransformStep
fn std.io.TransformStep.need_more_input(read: u64, written: u64) -> std.io.TransformStep
fn std.io.TransformStep.invalid_input(read: u64, written: u64) -> std.io.TransformStep
fn std.io.TransformStep.is_done(step: std.io.TransformStep) -> bool
linear struct std.io.FdLineReader { .. }
fn std.io.FdLineReader.new(move fd: std.os.Fd, label: str, opts: std.io.Options) -> std.io.FdLineReader
fn std.io.FdLineReader.line(r: std.io.FdLineReader) -> u64
fn std.io.FdLineReader.close(move r: std.io.FdLineReader) needs { std.sys.Fs } fails { std.sys.IoError }
fn std.io.FdLineReader.close_quiet(move r: std.io.FdLineReader) needs { std.sys.Fs }
fn std.io.FdLineReader.into_fd(move r: std.io.FdLineReader) -> std.os.Fd
fn std.io.FdLineReader.next_line(mut r: std.io.FdLineReader) -> Option<str> needs { std.sys.Fs } fails { std.sys.IoError, std.Malformed, std.io.TooLong }
fn std.io.FdLineReader.next_line_bytes(mut r: std.io.FdLineReader) -> Option<Vec<u8>> needs { std.sys.Fs } fails { std.sys.IoError, std.io.TooLong }
fn std.io.FdLineReader.try_next_line_bytes(mut r: std.io.FdLineReader) -> std.io.LineRead needs { std.sys.Fs } fails { std.sys.IoError, std.io.TooLong }
struct std.io.StdinLineReader { .. }
fn std.io.StdinLineReader.new(opts: std.io.Options) -> std.io.StdinLineReader
fn std.io.StdinLineReader.line(r: std.io.StdinLineReader) -> u64
fn std.io.StdinLineReader.next_line(mut r: std.io.StdinLineReader) -> Option<str> needs { std.sys.Stdio } fails { std.sys.IoError, std.Malformed, std.io.TooLong }
fn std.io.StdinLineReader.next_line_bytes(mut r: std.io.StdinLineReader) -> Option<Vec<u8>> needs { std.sys.Stdio } fails { std.sys.IoError, std.io.TooLong }
const std.io.STDOUT_BUFFER_BYTES: u64 = 65_536
struct std.io.StdoutWriter { .. }
fn std.io.StdoutWriter.new() -> std.io.StdoutWriter
fn std.io.StdoutWriter.with_capacity(cap: u64) -> std.io.StdoutWriter
fn std.io.StdoutWriter.len(w: std.io.StdoutWriter) -> u64
fn std.io.StdoutWriter.is_empty(w: std.io.StdoutWriter) -> bool
fn std.io.StdoutWriter.flush(mut w: std.io.StdoutWriter) needs { std.sys.Stdio } fails { std.sys.IoError }
fn std.io.StdoutWriter.write_bytes(mut w: std.io.StdoutWriter, bytes: [u8]) needs { std.sys.Stdio } fails { std.sys.IoError }
fn std.io.StdoutWriter.write_str(mut w: std.io.StdoutWriter, text: str) needs { std.sys.Stdio } fails { std.sys.IoError }
fn std.io.StdoutWriter.write_byte(mut w: std.io.StdoutWriter, b: u8) needs { std.sys.Stdio } fails { std.sys.IoError }
fn std.io.StdoutWriter.write_with(mut w: std.io.StdoutWriter, f: (mut std.bytes.Bytes) -> ()) needs { std.sys.Stdio } fails { std.sys.IoError }
fn std.io.StdoutWriter.finish(move w: std.io.StdoutWriter) needs { std.sys.Stdio } fails { std.sys.IoError }
trait std.Iter<T>
fn std.Iter.next(mut s: Self) -> Option<T> from {}
struct std.Range { cur: u64, end: u64 }
fn std.iter.range(start: u64, end: u64) -> std.Range
impl std.Iter<u64> for std.Range
fn std.iter.inclusive_bound<T>(move end: T) -> T
struct std.InclusiveRange { cur: u64, end: u64, done: bool }
fn std.iter.range_inclusive(start: u64, end: u64) -> std.InclusiveRange
impl std.Iter<u64> for std.InclusiveRange
fn std.iter.filter_map_fold<T, U, Acc>(xs: [T], move init: Acc, keep: T -> bool, transform: T -> U from { transform }, step: (move Acc, move U) -> Acc from { init, transform, step },) -> Acc
enum std.json.Token { Open, Close, OpenList, CloseList, Comma, Colon, Str, Number, True, False, Null, End, Missing, Other }
struct std.json.Bad { at: u64, field: Option<str> = Option.None, expected: str, found: std.json.Token }
struct std.json.Location { offset: u64, line: u64, column: u64 }
fn std.json.Bad.offset(b: std.json.Bad) -> u64
fn std.json.Bad.path(b: std.json.Bad) -> Option<str>
fn std.json.Bad.location(b: std.json.Bad, src: [u8]) -> std.json.Location
fn std.json.Bad.format(b: std.json.Bad) -> str
fn std.json.Bad.format_in(b: std.json.Bad, src: [u8]) -> str
struct std.json.Attrs { omit_empty: bool = false, rename: str = "", alias: str = "", rename_all: str = "", rename_all_fields: str = "", default: bool = false, flatten: bool = false, raw: bool = false, transparent: bool = false, tag: str = "", deny_unknown_fields: bool = false }
trait std.Json
fn std.Json.to_json(x: Self, mut out: [u8], mut at: u64)
fn std.Json.from_json(bytes: [u8], mut at: u64) -> Self from {} fails { std.json.Bad }
fn std.Json.from_json_at(bytes: [u8], mut at: u64, depth: u64) -> Self from {} fails { std.json.Bad }
fn std.Json.absent() -> Self from {} fails { std.json.Bad }
fn std.json.get_str(bytes: [u8], mut at: u64) -> str fails { std.json.Bad }
fn std.json.get_str_bytes(bytes: [u8], mut at: u64) -> std.bytes.Bytes fails { std.json.Bad }
impl std.Json for bool
impl std.Json for u8
impl std.Json for u16
impl std.Json for u32
impl std.Json for u64
impl std.Json for i8
impl std.Json for i16
impl std.Json for i32
impl std.Json for i64
impl std.Json for str
impl std.Json for f64
impl std.Json for f32
impl<T: std.Json> std.Json for Vec<T>
impl<T: std.Json> std.Json for Option<T>
impl<T: std.Json> std.Json for std.Map<str, T>
fn std.json.skip_unit_variant(bytes: [u8], mut at: u64, depth: u64, name: str) fails { std.json.Bad }
fn std.json.encode<T: std.Json>(x: T) -> str
fn std.json.decode_bytes<T: std.Json>(bytes: [u8]) -> T fails { std.json.Bad }
fn std.json.decode<T: std.Json>(text: str) -> T fails { std.json.Bad }
impl std.Json for std.json.Token
enum std.json.Kind { Null, Bool, Number, Str, Array, Object }
struct std.json.Cursor { .. }
struct std.json.Field { key_raw: [u8], value: std.json.Cursor }
fn std.json.key_eq(raw: [u8], want: str) -> bool
fn std.json.key_str(raw: [u8]) -> str fails { std.json.Bad }
fn std.json.Field.key_eq(f: std.json.Field, want: str) -> bool
fn std.json.Field.key_str(f: std.json.Field) -> str fails { std.json.Bad }
fn std.json.Cursor.new(src: [u8]) -> std.json.Cursor
fn std.json.Cursor.offset(c: std.json.Cursor) -> u64
fn std.json.Cursor.at_end(c: std.json.Cursor) -> bool
fn std.json.Cursor.kind(c: std.json.Cursor) -> std.json.Kind fails { std.json.Bad }
fn std.json.Cursor.skip_value(mut c: std.json.Cursor) fails { std.json.Bad }
fn std.json.Cursor.raw(c: std.json.Cursor) -> [u8] fails { std.json.Bad }
fn std.json.Cursor.decode<T: std.Json>(c: std.json.Cursor) -> T fails { std.json.Bad }
fn std.json.Cursor.to_pull(c: std.json.Cursor) -> std.json.Pull fails { std.json.Bad }
fn std.json.Cursor.as_null(c: std.json.Cursor) fails { std.json.Bad }
fn std.json.Cursor.as_bool(c: std.json.Cursor) -> bool fails { std.json.Bad }
fn std.json.Cursor.as_i64(c: std.json.Cursor) -> i64 fails { std.json.Bad }
fn std.json.Cursor.as_u64(c: std.json.Cursor) -> u64 fails { std.json.Bad }
fn std.json.Cursor.as_f64(c: std.json.Cursor) -> f64 fails { std.json.Bad }
fn std.json.Cursor.as_str_raw(c: std.json.Cursor) -> [u8] fails { std.json.Bad }
fn std.json.Cursor.as_str(c: std.json.Cursor) -> str fails { std.json.Bad }
fn std.json.Cursor.field(c: std.json.Cursor, key: str) -> std.json.Cursor fails { std.json.Bad }
fn std.json.Cursor.get_field(c: std.json.Cursor, key: str) -> Option<std.json.Cursor> fails { std.json.Bad }
fn std.json.Cursor.opt_field(c: std.json.Cursor, key: str) -> Option<std.json.Cursor> fails { std.json.Bad }
fn std.json.Cursor.opt_str(c: std.json.Cursor, key: str) -> Option<str> fails { std.json.Bad }
fn std.json.Cursor.opt_str_raw(c: std.json.Cursor, key: str) -> Option<[u8]> fails { std.json.Bad }
fn std.json.Cursor.opt_bool(c: std.json.Cursor, key: str) -> Option<bool> fails { std.json.Bad }
fn std.json.Cursor.opt_i64(c: std.json.Cursor, key: str) -> Option<i64> fails { std.json.Bad }
fn std.json.Cursor.opt_u64(c: std.json.Cursor, key: str) -> Option<u64> fails { std.json.Bad }
fn std.json.Cursor.opt_f64(c: std.json.Cursor, key: str) -> Option<f64> fails { std.json.Bad }
fn std.json.Cursor.str_or(c: std.json.Cursor, key: str, fallback: str) -> str fails { std.json.Bad }
fn std.json.Cursor.bool_or(c: std.json.Cursor, key: str, fallback: bool) -> bool fails { std.json.Bad }
fn std.json.Cursor.i64_or(c: std.json.Cursor, key: str, fallback: i64) -> i64 fails { std.json.Bad }
fn std.json.Cursor.u64_or(c: std.json.Cursor, key: str, fallback: u64) -> u64 fails { std.json.Bad }
fn std.json.Cursor.f64_or(c: std.json.Cursor, key: str, fallback: f64) -> f64 fails { std.json.Bad }
fn std.json.Cursor.index(c: std.json.Cursor, i: u64) -> std.json.Cursor fails { std.json.Bad }
fn std.json.Cursor.next_elem(mut c: std.json.Cursor) -> Option<std.json.Cursor> fails { std.json.Bad }
fn std.json.Cursor.next_field(mut c: std.json.Cursor) -> Option<std.json.Field> fails { std.json.Bad }
fn std.json.Cursor.next_doc(mut c: std.json.Cursor) -> Option<std.json.Cursor> fails { std.json.Bad }
struct std.json.Pull { .. }
struct std.json.KeyNeedle { .. }
fn std.json.Pull.new(src: [u8]) -> std.json.Pull
fn std.json.Pull.with_surrogates(src: [u8], surrogates: std.json.Surrogates) -> std.json.Pull
fn std.json.Pull.offset(p: std.json.Pull) -> u64
fn std.json.Pull.at_end(p: std.json.Pull) -> bool
fn std.json.Pull.enter_array(mut p: std.json.Pull) fails { std.json.Bad }
fn std.json.Pull.enter_object(mut p: std.json.Pull) fails { std.json.Bad }
fn std.json.Pull.next_elem_kind(mut p: std.json.Pull) -> Option<std.json.Kind> fails { std.json.Bad }
fn std.json.Pull.next_doc(mut p: std.json.Pull) -> Option<std.json.Kind> fails { std.json.Bad }
fn std.json.Pull.next_field_key(mut p: std.json.Pull) -> Option<[u8]> fails { std.json.Bad }
fn std.json.Pull.next_field_key_bytes(mut p: std.json.Pull, mut scratch: std.bytes.Bytes,) -> Option<[u8]> from { p, scratch } fails { std.json.Bad }
fn std.json.Pull.peek_kind(p: std.json.Pull) -> std.json.Kind fails { std.json.Bad }
fn std.json.Pull.read_null(mut p: std.json.Pull) fails { std.json.Bad }
fn std.json.Pull.read_bool(mut p: std.json.Pull) -> bool fails { std.json.Bad }
fn std.json.Pull.read_u64(mut p: std.json.Pull) -> u64 fails { std.json.Bad }
fn std.json.Pull.read_i64(mut p: std.json.Pull) -> i64 fails { std.json.Bad }
fn std.json.Pull.read_f64(mut p: std.json.Pull) -> f64 fails { std.json.Bad }
fn std.json.Pull.read_str_raw(mut p: std.json.Pull) -> [u8] fails { std.json.Bad }
fn std.json.Pull.read_str_bytes(mut p: std.json.Pull, mut scratch: std.bytes.Bytes,) -> [u8] from { p, scratch } fails { std.json.Bad }
fn std.json.Pull.read_str(mut p: std.json.Pull) -> str fails { std.json.Bad }
fn std.json.Pull.read_raw(mut p: std.json.Pull) -> [u8] fails { std.json.Bad }
fn std.json.Pull.decode<T: std.Json>(mut p: std.json.Pull) -> T fails { std.json.Bad }
fn std.json.Pull.skip_value(mut p: std.json.Pull) fails { std.json.Bad }
fn std.json.KeyNeedle.new(want: str) -> std.json.KeyNeedle
fn std.json.KeyNeedle.eq_raw(n: std.json.KeyNeedle, raw: [u8]) -> bool
struct std.json.ParseOptions { max_depth: u64 = std.json.MAX_DEPTH, surrogates: std.json.Surrogates = .Replace }
struct std.json.DocNode { .. }
struct std.json.DocField { value: DocNode, .. }
struct std.json.DocFields { .. }
struct std.json.DocElems { .. }
struct std.json.Doc { .. }
fn std.json.Doc.new() -> Doc
fn std.json.Doc.reset(mut doc: Doc)
fn std.json.Doc.parse_with(text: str, options: ParseOptions) -> Doc fails { std.json.Bad }
fn std.json.Doc.parse_bytes_with(bytes: [u8], options: ParseOptions) -> Doc fails { std.json.Bad }
fn std.json.Doc.parse(text: str) -> Doc fails { std.json.Bad }
fn std.json.Doc.parse_bytes(bytes: [u8]) -> Doc fails { std.json.Bad }
fn std.json.Doc.parse_into_with(mut doc: Doc, text: str, options: ParseOptions) fails { std.json.Bad }
fn std.json.Doc.parse_bytes_into_with(mut doc: Doc, bytes: [u8], options: ParseOptions) fails { std.json.Bad }
fn std.json.Doc.parse_into(mut doc: Doc, text: str) fails { std.json.Bad }
fn std.json.Doc.parse_bytes_into(mut doc: Doc, bytes: [u8]) fails { std.json.Bad }
fn std.json.Doc.is_empty(doc: Doc) -> bool
fn std.json.Doc.root(doc: Doc) -> DocNode from { doc }
fn std.json.Doc.raw(doc: Doc) -> [u8] from { doc }
fn std.json.Doc.decode<T: std.Json>(doc: Doc) -> T fails { std.json.Bad }
fn std.json.Doc.to_value(doc: Doc) -> std.json.Value
fn std.json.DocNode.kind(n: DocNode) -> std.json.Kind
fn std.json.DocNode.is_null(n: DocNode) -> bool
fn std.json.DocNode.is_bool(n: DocNode) -> bool
fn std.json.DocNode.is_number(n: DocNode) -> bool
fn std.json.DocNode.is_str(n: DocNode) -> bool
fn std.json.DocNode.is_array(n: DocNode) -> bool
fn std.json.DocNode.is_object(n: DocNode) -> bool
fn std.json.DocNode.len(n: DocNode) -> u64
fn std.json.DocNode.as_bool(n: DocNode) -> Option<bool>
fn std.json.DocNode.as_u64(n: DocNode) -> Option<u64>
fn std.json.DocNode.as_i64(n: DocNode) -> Option<i64>
fn std.json.DocNode.as_f64(n: DocNode) -> Option<f64>
fn std.json.DocNode.as_str(n: DocNode) -> Option<str>
fn std.json.DocNode.as_str_bytes(n: DocNode) -> Option<[u8]> from { n }
fn std.json.DocNode.raw_bytes(n: DocNode) -> [u8] from { n }
fn std.json.DocNode.get(n: DocNode, key: str) -> Option<DocNode> from { n }
fn std.json.DocNode.at(n: DocNode, index: u64) -> Option<DocNode> from { n }
fn std.json.DocNode.elems(n: DocNode) -> DocElems
fn std.json.DocNode.fields(n: DocNode) -> DocFields
fn std.json.DocNode.to_value(n: DocNode) -> std.json.Value
fn std.json.DocField.key(f: DocField) -> [u8] from { f }
fn std.json.DocField.key_eq(f: DocField, want: str) -> bool
fn std.json.DocField.key_str(f: DocField) -> str
fn std.json.DocElems.next(mut it: DocElems, n: DocNode) -> Option<DocNode> from { n }
fn std.json.DocFields.next(mut it: DocFields, n: DocNode) -> Option<DocField> from { n }
struct std.json.Number { text: str }
impl std.Json for std.json.Number
enum std.json.Value { Null, Bool { value: bool }, Number { value: std.json.Number }, Str { value: str }, List { items: buf<std.json.Value> }, Object { keys: buf<str>, values: buf<std.json.Value> } }
const std.json.MAX_DEPTH: u64 = 128
const std.json.MAX_VALUE_DEPTH: u64 = 256
impl std.Json for std.json.Value
impl std.Show for std.json.Value
fn std.json.decode_value_bytes(bytes: [u8], max_depth: u64) -> std.json.Value fails { std.json.Bad }
fn std.json.Value.get(v: std.json.Value, key: str) -> std.json.Value fails { NotFound }
struct std.json.ObjectBuilder { keys: buf<str>, values: buf<std.json.Value> }
fn std.json.object() -> std.json.ObjectBuilder
fn std.json.ObjectBuilder.push(mut o: std.json.ObjectBuilder, key: str, value: std.json.Value)
fn std.json.ObjectBuilder.finish(move o: std.json.ObjectBuilder) -> std.json.Value
fn std.json.Value.at(v: std.json.Value, i: u64) -> std.json.Value fails { NotFound }
fn std.json.find_escape(bytes: [u8], from: u64) -> u64
fn std.json.put(mut out: [u8], mut at: u64, s: str)
fn std.json.put_raw(mut out: [u8], mut at: u64, s: str) fails { std.json.Bad }
fn std.json.put_raw_or_null(mut out: [u8], mut at: u64, s: str)
fn std.json.put_f64(mut out: [u8], mut at: u64, x: f64)
fn std.json.put_f32(mut out: [u8], mut at: u64, x: f32)
fn std.json.put_str_bytes(mut out: [u8], mut at: u64, bytes: [u8])
fn std.json.put_str(mut out: [u8], mut at: u64, s: str)
fn std.json.bytes_encoded_len(bytes: [u8]) -> u64
fn std.json.str_encoded_len(s: str) -> u64
fn std.json.push_escape_byte(mut out: std.bytes.Bytes, c: u8)
struct std.json.PutStrOptions { escape_del: bool = false, escape_non_ascii: bool = false }
fn std.json.push_escape_byte_with(mut out: std.bytes.Bytes, c: u8, escape_del: bool)
fn std.json.try_push_str_bytes_spare(mut w: std.bytes.SpareWriter, bytes: [u8]) -> bool
fn std.json.push_str_bytes(mut out: std.bytes.Bytes, bytes: [u8])
fn std.json.push_str(mut out: std.bytes.Bytes, s: str)
fn std.json.push_str_bytes_with(mut out: std.bytes.Bytes, bytes: [u8], options: std.json.PutStrOptions)
fn std.json.push_str_with(mut out: std.bytes.Bytes, s: str, options: std.json.PutStrOptions)
const std.json.MAX_PRETTY_INDENT: u64 = 256
const std.json.DEFAULT_MAX_PRETTY_OUTPUT: u64 = 67_108_864
struct std.json.PrettyOptions { indent: u64 = 2, max_output: u64 = 0, escape_non_ascii: bool = false }
fn std.json.format_pretty_into(raw: [u8], options: std.json.PrettyOptions, mut out: std.bytes.Bytes) fails { std.json.Bad }
fn std.json.format_pretty_with(raw: str, options: std.json.PrettyOptions) -> str fails { std.json.Bad }
fn std.json.format_pretty(raw: str) -> str fails { std.json.Bad }
fn std.json.encode_pretty_into<T: std.Json>(x: T, options: std.json.PrettyOptions, mut out: std.bytes.Bytes)
fn std.json.encode_pretty_with<T: std.Json>(x: T, options: std.json.PrettyOptions) -> str
fn std.json.encode_pretty<T: std.Json>(x: T) -> str
fn std.json.Doc.encode(doc: Doc) -> str
fn std.json.Doc.encode_into(doc: Doc, mut out: std.bytes.Bytes)
fn std.json.DocNode.encode(n: DocNode) -> str
fn std.json.DocNode.encode_into(n: DocNode, mut out: std.bytes.Bytes)
enum std.json.FramerError { Syntax, Truncated, MaxDepth, ValueTooLarge }
struct std.json.FramerOptions { max_depth: u64 = std.json.MAX_DEPTH, max_value_bytes: Option<u64> = .None }
enum std.json.ValueSpan { Chunk { from: u64, to: u64 }, Buffered { len: u64 } }
enum std.json.FeedResult { Value { span: ValueSpan, consumed: u64 }, NeedMore, Invalid { at: u64, reason: FramerError }, Eof }
struct std.json.Framer { .. }
fn std.json.Framer.new() -> Framer
fn std.json.Framer.with_options(options: FramerOptions) -> Framer
fn std.json.Framer.reset(mut f: Framer)
fn std.json.Framer.is_idle(f: Framer) -> bool
fn std.json.Framer.stream_offset(f: Framer) -> u64
fn std.json.Framer.depth(f: Framer) -> u64
fn std.json.Framer.buffered_len(f: Framer) -> u64
fn std.json.Framer.value(f: Framer, chunk: [u8], span: ValueSpan) -> [u8]
fn std.json.Framer.feed(mut f: Framer, chunk: [u8]) -> FeedResult
fn std.json.Framer.finish(mut f: Framer) -> FeedResult
fn std.json.Framer.feed_eof(mut f: Framer, chunk: [u8], eof: bool) -> FeedResult
fn std.json.is_ws(c: u8) -> bool
fn std.json.is_simple_escape(c: u8) -> bool
fn std.json.skip_ws(bytes: [u8], at: u64) -> u64
fn std.json.stop_at(bytes: [u8], from: u64) -> u64
fn std.json.decode_hex4(bytes: [u8], at: u64) -> Option<u32>
enum std.json.Surrogates { Replace, Reject }
struct std.json.DecodedEscape { cp: u32, next: u64 }
fn std.json.decode_escape_at(bytes: [u8], at: u64, surrogates: std.json.Surrogates,) -> Option<std.json.DecodedEscape>
struct std.json.StringSpan { end: u64, has_escape: bool }
fn std.json.scan_string_span(bytes: [u8], at: u64, surrogates: std.json.Surrogates,) -> Option<std.json.StringSpan>
fn std.json.lex(bytes: [u8], mut at: u64) -> std.json.Token
fn std.json_digits(bytes: [u8], from: u64, nd: u64, w: u64) -> (u64, u64)
fn std.json.skip_value_at(bytes: [u8], mut at: u64, base_depth: u64) fails { std.json.Bad }
fn std.json.skip_value(bytes: [u8], mut at: u64) fails { std.json.Bad }
fn std.json.raw_value_at(bytes: [u8], mut at: u64, depth: u64) -> str fails { std.json.Bad }
fn std.json.check_depth_at(bytes: [u8], start: u64, base_depth: u64) fails { std.json.Bad }
impl<T: std.Json> std.Json for std.FieldPatch<T>
fn std.json.Cursor.patch_field<T: std.Json>(c: Cursor, key: str) -> std.FieldPatch<T> fails { Bad }
trait std.JsonSchema
fn std.JsonSchema.json_schema() -> std.json.Value
impl std.JsonSchema for bool
impl std.JsonSchema for str
impl std.JsonSchema for f32
impl std.JsonSchema for f64
impl std.JsonSchema for u8
impl std.JsonSchema for u16
impl std.JsonSchema for u32
impl std.JsonSchema for u64
impl std.JsonSchema for i8
impl std.JsonSchema for i16
impl std.JsonSchema for i32
impl std.JsonSchema for i64
impl std.JsonSchema for std.json.Number
impl std.JsonSchema for std.json.Value
impl<T: std.JsonSchema> std.JsonSchema for Vec<T>
impl<T: std.JsonSchema> std.JsonSchema for std.Map<str, T>
impl<T: std.JsonSchema> std.JsonSchema for Option<T>
impl<T: std.JsonSchema> std.JsonSchema for std.FieldPatch<T>
fn std.json.Value.parse(text: str) -> Value fails { Bad }
fn std.json.Value.parse_bytes(bytes: [u8]) -> Value fails { Bad }
fn std.json.Value.encode(v: Value) -> str
fn std.json.Value.from_i64(n: i64) -> Value
fn std.json.Value.from_u64(n: u64) -> Value
fn std.json.Value.from_f64(n: f64) -> Value
fn std.json.Value.kind(v: Value) -> Kind
fn std.json.Value.is_null(v: Value) -> bool
fn std.json.Value.is_bool(v: Value) -> bool
fn std.json.Value.is_number(v: Value) -> bool
fn std.json.Value.is_str(v: Value) -> bool
fn std.json.Value.is_array(v: Value) -> bool
fn std.json.Value.is_object(v: Value) -> bool
fn std.json.Value.len(v: Value) -> u64
fn std.json.Value.as_bool(v: Value) -> Option<bool>
fn std.json.Value.as_str(v: Value) -> Option<str>
fn std.json.Value.as_str_view(v: Value) -> Option<view str>
fn std.json.Value.as_i64(v: Value) -> Option<i64>
fn std.json.Value.as_u64(v: Value) -> Option<u64>
fn std.json.Value.as_f64(v: Value) -> Option<f64>
fn std.json.Value.get_view(v: Value, key: str) -> Option<view Value>
fn std.json.Value.get_first_view(v: Value, key: str) -> Option<view Value>
fn std.json.Value.at_view(v: Value, i: u64) -> Option<view Value>
struct std.json.Writer { .. }
fn std.json.Writer.new() -> Writer
fn std.json.Writer.with_capacity(cap: u64) -> Writer
fn std.json.Writer.from_bytes(move out: std.bytes.Bytes) -> Writer
fn std.json.Writer.len(w: Writer) -> u64
fn std.json.Writer.is_empty(w: Writer) -> bool
fn std.json.Writer.depth(w: Writer) -> u64
fn std.json.Writer.view_of(w: Writer) -> [u8]
fn std.json.Writer.reserve(mut w: Writer, spare: u64)
fn std.json.Writer.clear(mut w: Writer) requires w.scope_depth == 0
fn std.json.Writer.finish_bytes(move w: Writer) -> std.bytes.Bytes requires w.depth == 0
fn std.json.Writer.finish(move w: Writer) -> str requires w.depth == 0
fn std.json.Writer.begin_object(mut w: Writer)
fn std.json.Writer.end_object(mut w: Writer) requires w.depth > w.scope_depth
fn std.json.Writer.begin_array(mut w: Writer)
fn std.json.Writer.end_array(mut w: Writer) requires w.depth > w.scope_depth
fn std.json.Writer.key(mut w: Writer, name: str)
fn std.json.Writer.object(mut w: Writer, body: (mut Writer) -> () fails E) fails E
fn std.json.Writer.array(mut w: Writer, body: (mut Writer) -> () fails E) fails E
fn std.json.Writer.newline(mut w: Writer) requires w.depth == 0
fn std.json.Writer.null(mut w: Writer)
fn std.json.Writer.bool(mut w: Writer, v: bool)
fn std.json.Writer.i64(mut w: Writer, v: i64)
fn std.json.Writer.u64(mut w: Writer, v: u64)
fn std.json.Writer.f64(mut w: Writer, v: f64)
fn std.json.Writer.f32(mut w: Writer, v: f32)
fn std.json.Writer.str(mut w: Writer, v: str)
fn std.json.Writer.str_with(mut w: Writer, v: str, options: PutStrOptions)
fn std.json.Writer.value<T: std.Json>(mut w: Writer, v: T)
fn std.json.Writer.raw(mut w: Writer, json: str) fails { Bad }
fn std.json.Writer.field_null(mut w: Writer, name: str)
fn std.json.Writer.field_bool(mut w: Writer, name: str, v: bool)
fn std.json.Writer.field_i64(mut w: Writer, name: str, v: i64)
fn std.json.Writer.field_u64(mut w: Writer, name: str, v: u64)
fn std.json.Writer.field_f64(mut w: Writer, name: str, v: f64)
fn std.json.Writer.field_f32(mut w: Writer, name: str, v: f32)
fn std.json.Writer.field_str(mut w: Writer, name: str, v: str)
fn std.json.Writer.field<T: std.Json>(mut w: Writer, name: str, v: T)
fn std.json.Writer.field_opt<T: std.Json>(mut w: Writer, name: str, v: Option<T>) requires w.depth > 0 && w.in_object() && !w.after_key
fn std.json.Writer.field_patch<T: std.Json>(mut w: Writer, name: str, v: std.FieldPatch<T>) requires w.depth > 0 && w.in_object() && !w.after_key
fn std.json.Writer.field_raw(mut w: Writer, name: str, json: str) fails { Bad }
fn std.json.Writer.field_object(mut w: Writer, name: str, body: (mut Writer) -> () fails E) fails E
fn std.json.Writer.field_array(mut w: Writer, name: str, body: (mut Writer) -> () fails E) fails E
enum std.log.Level { Trace, Debug, Info, Warn, Error }
fn std.log.Level.as_str(level: Level) -> str
fn std.log.Level.severity(level: Level) -> u8
enum std.log.Field { Str(view str, view str), Int(view str, i64), Uint(view str, u64), Float(view str, f64), Bool(view str, bool) }
fn std.log.Field.key(f: Field) -> view str
struct std.log.TraceId { .. }
fn std.log.TraceId.from_u64s(hi: u64, lo: u64) -> Option<TraceId>
fn std.log.TraceId.from_bytes(b: [u8; 16]) -> Option<TraceId>
fn std.log.TraceId.to_bytes(id: TraceId) -> [u8; 16]
fn std.log.TraceId.hi(id: TraceId) -> u64
fn std.log.TraceId.lo(id: TraceId) -> u64
fn std.log.TraceId.to_hex(id: TraceId) -> str
fn std.log.TraceId.from_hex(s: str) -> Option<TraceId>
struct std.log.SpanId { .. }
fn std.log.SpanId.from_u64(raw: u64) -> Option<SpanId>
fn std.log.SpanId.from_bytes(b: [u8; 8]) -> Option<SpanId>
fn std.log.SpanId.to_bytes(id: SpanId) -> [u8; 8]
fn std.log.SpanId.as_u64(id: SpanId) -> u64
fn std.log.SpanId.to_hex(id: SpanId) -> str
fn std.log.SpanId.from_hex(s: str) -> Option<SpanId>
struct std.log.SpanContext { trace_id: TraceId, span_id: SpanId, flags: u8, is_remote: bool = false }
fn std.log.SpanContext.is_sampled(c: SpanContext) -> bool
fn std.log.SpanContext.child(c: SpanContext, span_id: SpanId) -> SpanContext
fn std.log.SpanContext.to_traceparent_bytes(c: SpanContext) -> [u8; 55]
fn std.log.SpanContext.to_traceparent(c: SpanContext) -> str
fn std.log.SpanContext.parse_traceparent(raw: [u8]) -> Option<SpanContext>
linear struct std.log.SpanOpen { ctx: SpanContext, parent_id: Option<SpanId>, start_ns: u64 }
fn std.log.SpanOpen.new(ctx: SpanContext, parent_id: Option<SpanId>, start_ns: u64) -> SpanOpen
fn std.log.SpanOpen.into_parts(move open: SpanOpen) -> (SpanContext, Option<SpanId>, u64)
enum std.log.SpanStatus { Unset, Ok, Error }
linear struct std.log.Span { priv _: std.Pinned, .. }
fn std.log.Span.context(s: Span) -> Option<SpanContext>
fn std.log.Span.is_active(s: Span) -> bool
fn std.log.Span.set_status(mut s: Span, status: SpanStatus)
fn std.log.Span.mark_error(mut s: Span)
fn std.log.Span.end(move s: Span) needs { std.Log }
fn std.log.Span.end_with(move s: Span, status: SpanStatus, fields: [Field]) needs { std.Log }
shareable service std.Log default std.Log.Null
fn std.Log.enabled(level: Level, target: str) -> bool
fn std.Log.emit(level: Level, target: str, ctx: Option<SpanContext>, msg: str, fields: [Field])
fn std.Log.begin_span(level: Level, target: str, parent: Option<SpanContext>, name: str, fields: [Field]) -> Option<SpanOpen>
fn std.Log.end_span(move open: SpanOpen, status: SpanStatus, fields: [Field])
layer std.Log.Null: std.Log
fn std.Log.log(level: Level, target: str, msg: str, fields: [Field] = EMPTY_FIELDS, ctx: Option<SpanContext> = .None) needs { std.Log }
fn std.Log.trace(msg: str, fields: [Field] = EMPTY_FIELDS) needs { std.Log }
fn std.Log.debug(msg: str, fields: [Field] = EMPTY_FIELDS) needs { std.Log }
fn std.Log.info(msg: str, fields: [Field] = EMPTY_FIELDS) needs { std.Log }
fn std.Log.warn(msg: str, fields: [Field] = EMPTY_FIELDS) needs { std.Log }
fn std.Log.error(msg: str, fields: [Field] = EMPTY_FIELDS) needs { std.Log }
fn std.Log.span_at(level: Level, target: str, parent: Option<SpanContext>, name: str, fields: [Field] = EMPTY_FIELDS) -> Span needs { std.Log }
fn std.Log.span(name: str, fields: [Field] = EMPTY_FIELDS) -> Span needs { std.Log }
fn std.Log.with_span<R: ?Discard>(name: str, fields: [Field] = EMPTY_FIELDS, body: () -> R from { body } fails E,) -> R needs { std.Log } fails E
struct std.Map<K, V> { .. }
fn std.Map.new<K, V>() -> std.Map<K, V>
fn std.Map.with_capacity<K, V>(n: u64) -> std.Map<K, V>
fn std.Map.capacity<K, V>(m: std.Map<K, V>) -> u64
fn std.Map.reserve<K, V>(mut m: std.Map<K, V>, additional: u64)
impl<K, V> std.Default for std.Map<K, V>
fn std.Map.len<K, V>(m: std.Map<K, V>) -> u64
fn std.Map.is_empty<K, V>(m: std.Map<K, V>) -> bool
fn std.Map.clear<K, V>(mut m: std.Map<K, V>)
fn std.Map.keys_view<K, V>(m: std.Map<K, V>) -> [K]
fn std.Map.values_view<K, V>(m: std.Map<K, V>) -> [V]
fn std.Map.get<K: std.Eq + std.Hash, V: std.Clone>(m: std.Map<K, V>, k: K) -> V fails { std.NotFound }
fn std.Map.get_str<V: std.Clone>(m: std.Map<str, V>, key: str) -> V fails { std.NotFound }
fn std.Map.lookup<K: std.Eq + std.Hash, V: std.Clone>(m: std.Map<K, V>, k: K) -> std.Option<V>
fn std.Map.lookup_str<V: std.Clone>(m: std.Map<str, V>, key: str) -> std.Option<V>
fn std.Map.lookup_bytes<V: std.Clone>(m: std.Map<str, V>, key: [u8]) -> std.Option<V>
fn std.Map.get_cloned<K: std.Eq + std.Hash, V: std.Clone>(m: std.Map<K, V>, k: K) -> std.Option<V>
fn std.Map.get_cloned_str<V: std.Clone>(m: std.Map<str, V>, key: str) -> std.Option<V>
fn std.Map.get_view<K: std.Eq + std.Hash, V>(m: std.Map<K, V>, k: K) -> std.Option<view V>
fn std.Map.get_view_str<V>(m: std.Map<str, V>, key: str) -> std.Option<view V>
fn std.Map.contains<K: std.Eq + std.Hash, V>(m: std.Map<K, V>, k: K) -> bool
fn std.Map.contains_str<V>(m: std.Map<str, V>, key: str) -> bool
fn std.Map.contains_bytes<V>(m: std.Map<str, V>, key: [u8]) -> bool
fn std.Map.keys<K: std.Clone, V>(m: std.Map<K, V>) -> std.Vec<K>
fn std.Map.values<K, V: std.Clone>(m: std.Map<K, V>) -> std.Vec<V>
fn std.Map.index_of<K: std.Eq + std.Hash, V>(m: std.Map<K, V>, k: K) -> u64 fails { std.NotFound }
fn std.Map.index_of_str<V>(m: std.Map<str, V>, key: str) -> u64 fails { std.NotFound }
fn std.Map.index_of_slice<T: std.Eq + std.Hash, V>(m: std.Map<std.Vec<T>, V>, k: [T]) -> u64 fails { std.NotFound }
fn std.Map.find<K, V>(m: std.Map<K, V>, h: u64, is: K -> bool) -> u64 fails { std.NotFound }
fn std.Map.index_of_opt<K: std.Eq + std.Hash, V>(m: Map<K, V>, k: K) -> Option<u64>
fn std.Map.index_of_str_opt<V>(m: Map<str, V>, key: str) -> Option<u64>
fn std.Map.index_of_slice_opt<T: std.Eq + std.Hash, V>(m: Map<Vec<T>, V>, k: [T]) -> Option<u64>
fn std.Map.ensure<K: std.Eq + std.Hash, V>(mut m: Map<K, V>, move k: K, move init: V) -> u64
fn std.Map.ensure_str<V>(mut m: Map<str, V>, key: view str, move val: V) -> u64
fn std.Map.ensure_default<K: std.Eq + std.Hash, V: std.Default>(mut m: Map<K, V>, move k: K) -> u64
fn std.Map.push_entry<K: std.Eq + std.Hash, T>(mut m: Map<K, Vec<T>>, move k: K, move item: T)
fn std.Map.push_at<K, T>(mut m: Map<K, Vec<T>>, i: u64, move item: T)
fn std.Map.pop_at<K, T>(mut m: Map<K, Vec<T>>, i: u64) -> T fails { NotFound }
fn std.Map.with_value_mut<K, V>(mut m: Map<K, V>, i: u64, f: (mut V) -> ())
fn std.Map.put<K: std.Eq + std.Hash, V>(mut m: Map<K, V>, move k: K, move v: V) -> u64
fn std.Map.replace<K: std.Eq + std.Hash, V>(mut m: Map<K, V>, move k: K, move v: V) -> Option<V>
fn std.Map.take_or<K: std.Eq + std.Hash, V>(mut m: Map<K, V>, k: K, move fallback: V) -> V
fn std.Map.take_or_default<K: std.Eq + std.Hash, V: std.Default>(mut m: Map<K, V>, k: K) -> V
struct std.OrderedMap<K, V> { .. }
fn std.OrderedMap.new<K, V>() -> std.OrderedMap<K, V>
fn std.OrderedMap.with_capacity<K, V>(n: u64) -> std.OrderedMap<K, V>
fn std.OrderedMap.capacity<K, V>(m: std.OrderedMap<K, V>) -> u64
fn std.OrderedMap.len<K, V>(m: std.OrderedMap<K, V>) -> u64
fn std.OrderedMap.is_empty<K, V>(m: std.OrderedMap<K, V>) -> bool
fn std.OrderedMap.clear<K, V>(mut m: std.OrderedMap<K, V>)
fn std.OrderedMap.contains<K: std.Eq + std.Hash, V>(m: std.OrderedMap<K, V>, k: K) -> bool
fn std.OrderedMap.get<K: std.Eq + std.Hash, V: std.Clone>(m: std.OrderedMap<K, V>, k: K) -> V fails { NotFound }
fn std.OrderedMap.get_cloned<K: std.Eq + std.Hash, V: std.Clone>(m: std.OrderedMap<K, V>, k: K) -> Option<V>
fn std.OrderedMap.get_view<K: std.Eq + std.Hash, V>(m: std.OrderedMap<K, V>, k: K) -> Option<view V>
fn std.OrderedMap.insert<K: std.Eq + std.Hash, V>(mut m: std.OrderedMap<K, V>, move k: K, move v: V)
fn std.OrderedMap.replace<K: std.Eq + std.Hash, V>(mut m: std.OrderedMap<K, V>, move k: K, move v: V) -> Option<V>
fn std.OrderedMap.remove<K: std.Eq + std.Hash, V>(mut m: std.OrderedMap<K, V>, k: K) -> Option<V>
fn std.OrderedMap.keys<K: std.Clone, V>(m: std.OrderedMap<K, V>) -> Vec<K>
fn std.OrderedMap.values<K, V: std.Clone>(m: std.OrderedMap<K, V>) -> Vec<V>
fn std.OrderedMap.entries<K: std.Clone, V: std.Clone>(m: std.OrderedMap<K, V>) -> Vec<(K, V)>
fn std.OrderedMap.into_entries<K, V>(move m: std.OrderedMap<K, V>) -> Vec<(K, V)>
fn std.OrderedMap.for_each<K, V>(m: std.OrderedMap<K, V>, f: (K, V) -> () fails E) fails E
fn std.OrderedMap.for_each_mut<K, V>(mut m: std.OrderedMap<K, V>, f: (K, mut V) -> () fails E) fails E
fn std.OrderedMap.at_index<K: std.Clone, V: std.Clone>(m: std.OrderedMap<K, V>, i: u64) -> (K, V) fails { NotFound }
fn std.OrderedMap.key_at<K: std.Clone, V>(m: std.OrderedMap<K, V>, i: u64) -> K fails { NotFound }
fn std.OrderedMap.value_at<K, V: std.Clone>(m: std.OrderedMap<K, V>, i: u64) -> V fails { NotFound }
fn std.OrderedMap.key_view_at<K, V>(m: std.OrderedMap<K, V>, i: u64) -> Option<view K>
fn std.OrderedMap.value_view_at<K, V>(m: std.OrderedMap<K, V>, i: u64) -> Option<view V>
impl<K, V> std.Default for std.OrderedMap<K, V>
impl<K: std.Eq, V: std.Eq> std.Eq for std.OrderedMap<K, V>
impl<K: std.Show, V: std.Show> std.Show for std.OrderedMap<K, V>
trait std.SipHash
fn std.SipHash.sip_hash(x: Self, key: std.crypto.SipKey) -> u64
impl std.SipHash for str
impl std.SipHash for [u8]
impl std.SipHash for std.bytes.Bytes
impl std.SipHash for Vec<u8>
impl std.SipHash for bool
impl std.SipHash for u8
impl std.SipHash for u16
impl std.SipHash for u32
impl std.SipHash for u64
impl std.SipHash for i8
impl std.SipHash for i16
impl std.SipHash for i32
impl std.SipHash for i64
struct std.SecureMap<K, V> { .. }
fn std.SecureMap.new<K, V>() -> SecureMap<K, V> needs { std.sys.Random } fails { std.sys.IoError }
fn std.SecureMap.with_key<K, V>(key: std.crypto.SipKey) -> SecureMap<K, V>
fn std.SecureMap.with_capacity<K, V>(cap: u64) -> SecureMap<K, V> needs { std.sys.Random } fails { std.sys.IoError }
fn std.SecureMap.with_key_and_capacity<K, V>(key: std.crypto.SipKey, cap: u64) -> SecureMap<K, V>
fn std.SecureMap.len<K, V>(m: SecureMap<K, V>) -> u64
fn std.SecureMap.is_empty<K, V>(m: SecureMap<K, V>) -> bool
fn std.SecureMap.contains<K: Eq + SipHash, V>(m: SecureMap<K, V>, k: K) -> bool
fn std.SecureMap.keys<K: Clone, V>(m: SecureMap<K, V>) -> Vec<K>
fn std.SecureMap.values<K, V: Clone>(m: SecureMap<K, V>) -> Vec<V>
fn std.SecureMap.keys_view<K, V>(m: SecureMap<K, V>) -> [K]
fn std.SecureMap.values_view<K, V>(m: SecureMap<K, V>) -> [V]
fn std.SecureMap.values_view_mut<K, V>(mut m: SecureMap<K, V>) -> [V]
fn std.SecureMap.get<K: Eq + SipHash, V: Clone>(m: SecureMap<K, V>, k: K) -> V fails { NotFound }
fn std.SecureMap.get_cloned<K: Eq + SipHash, V: Clone>(m: SecureMap<K, V>, k: K) -> Option<V>
fn std.SecureMap.get_view<K: Eq + SipHash, V>(m: SecureMap<K, V>, k: K) -> Option<view V>
fn std.SecureMap.get_cloned_str<V: Clone>(m: SecureMap<str, V>, key: str) -> Option<V>
fn std.SecureMap.get_view_str<V>(m: SecureMap<str, V>, key: str) -> Option<view V>
fn std.SecureMap.contains_str<V>(m: SecureMap<str, V>, key: str) -> bool
fn std.SecureMap.index_of_str_opt<V>(m: SecureMap<str, V>, key: str) -> Option<u64>
fn std.SecureMap.index_of_slice<V>(m: SecureMap<Vec<u8>, V>, k: [u8]) -> u64 fails { NotFound }
fn std.SecureMap.index_of_slice_opt<V>(m: SecureMap<Vec<u8>, V>, k: [u8]) -> Option<u64>
fn std.SecureMap.push_at<K, T>(mut m: SecureMap<K, Vec<T>>, i: u64, move item: T)
fn std.SecureMap.with_value_mut<K, V>(mut m: SecureMap<K, V>, i: u64, f: (mut V) -> ())
fn std.SecureMap.insert<K: Eq + SipHash, V>(mut m: SecureMap<K, V>, move k: K, move v: V)
fn std.SecureMap.put<K: Eq + SipHash, V>(mut m: SecureMap<K, V>, move k: K, move v: V) -> u64
fn std.SecureMap.ensure_str<V>(mut m: SecureMap<str, V>, key: view str, move val: V) -> u64
fn std.SecureMap.remove<K: Eq + SipHash, V>(mut m: SecureMap<K, V>, k: K) -> Option<V>
fn std.SecureMap.clear<K, V>(mut m: SecureMap<K, V>)
fn std.SecureMap.for_each<K, V>(m: SecureMap<K, V>, f: (K, V) -> () fails E) fails E
fn std.SecureMap.retain<K: Eq + SipHash, V>(mut m: SecureMap<K, V>, keep: (K, V) -> bool fails E) fails E
fn std.json.encode_secure_map<T: std.Json>(m: std.SecureMap<str, T>) -> str
fn std.json.decode_secure_map_bytes_with_key<T: std.Json>(bytes: [u8], key: std.crypto.SipKey) -> std.SecureMap<str, T> fails { std.json.Bad }
fn std.json.decode_secure_map_bytes<T: std.Json>(bytes: [u8]) -> std.SecureMap<str, T> needs { std.sys.Random } fails { std.json.Bad, std.sys.IoError }
fn std.json.decode_secure_map<T: std.Json>(text: str) -> std.SecureMap<str, T> needs { std.sys.Random } fails { std.json.Bad, std.sys.IoError }
fn std.Map.for_each<K, V>(m: Map<K, V>, f: (K, V) -> () fails E) fails E
fn std.Map.for_each_mut<K, V>(mut m: Map<K, V>, f: (K, mut V) -> () fails E) fails E
fn std.Map.values_view_mut<K, V>(mut m: Map<K, V>) -> [V]
fn std.Map.entries<K: std.Clone, V: std.Clone>(m: Map<K, V>) -> Vec<(K, V)>
fn std.Map.into_entries<K, V>(move m: Map<K, V>) -> Vec<(K, V)>
fn std.Map.retain<K: std.Eq + std.Hash, V>(mut m: Map<K, V>, keep: (K, V) -> bool fails E) fails E
fn std.Map.get_or_insert_with<K: std.Eq + std.Hash, V: std.Clone>(mut m: Map<K, V>, move k: K, make: () -> V fails E) -> V fails E
fn std.Map.update_or_insert<K: std.Eq + std.Hash, V>(mut m: Map<K, V>, move k: K, make: () -> V from { make } fails E, update: (mut V) -> () fails E,) -> u64 fails E
fn std.Map.update_or_insert_str<V>(mut m: Map<str, V>, key: view str, make: () -> V from { make } fails E, update: (mut V) -> () fails E,) -> u64 fails E
fn std.Map.modify<K: std.Eq + std.Hash, V>(mut m: Map<K, V>, k: K, f: (mut V) -> () fails E,) -> bool fails E
impl<K: std.Eq + std.Hash, V: std.Eq> std.Eq for Map<K, V>
impl<K: std.Show, V: std.Show> std.Show for Map<K, V>
struct std.Set<T> { .. }
fn std.Set.new<T>() -> Set<T>
fn std.Set.with_capacity<T>(n: u64) -> Set<T>
fn std.Set.capacity<T>(s: Set<T>) -> u64
fn std.Set.reserve<T>(mut s: Set<T>, additional: u64)
impl<T> std.Default for Set<T>
fn std.Set.len<T>(s: Set<T>) -> u64
fn std.Set.is_empty<T>(s: Set<T>) -> bool
fn std.Set.clear<T>(mut s: Set<T>)
fn std.Set.contains<T: std.Eq + std.Hash>(s: Set<T>, x: T) -> bool
fn std.Set.contains_str(s: Set<str>, key: str) -> bool
fn std.Set.contains_bytes(s: Set<str>, key: [u8]) -> bool
fn std.Set.insert<T: std.Eq + std.Hash>(mut s: Set<T>, move x: T) -> bool
fn std.Set.insert_str_view(mut s: Set<str>, key: view str) -> bool
fn std.Set.remove<T: std.Eq + std.Hash>(mut s: Set<T>, x: T) -> bool
fn std.Set.shift_remove<T: std.Eq + std.Hash>(mut s: Set<T>, x: T) -> bool
fn std.Set.items<T: std.Clone>(s: Set<T>) -> Vec<T>
fn std.Set.items_view<T>(s: Set<T>) -> [T]
fn std.Set.for_each<T>(s: Set<T>, f: T -> () fails E) fails E
fn std.Set.retain<T: std.Eq + std.Hash>(mut s: Set<T>, keep: T -> bool fails E) fails E
impl<T: std.Eq + std.Hash> std.Eq for Set<T>
impl<T: std.Show> std.Show for Set<T>
fn std.Map.insert<K: std.Eq + std.Hash, V>(mut m: Map<K, V>, move k: K, move v: V)
fn std.Map.insert_str_view<V>(mut m: Map<str, V>, key: view str, move val: V)
fn std.Map.remove<K: std.Eq + std.Hash, V>(mut m: Map<K, V>, k: K) -> Option<V>
fn std.Map.shift_remove<K: std.Eq + std.Hash, V>(mut m: Map<K, V>, k: K) -> Option<V>
const std.f64.PI: f64 = 3.141_592_653_589_793
const std.f64.TAU: f64 = 6.283_185_307_179_586
const std.f64.HALF_PI: f64 = 1.570_796_326_794_896_6
const std.f64.INV_PI: f64 = 0.318_309_886_183_790_7
const std.f64.E: f64 = 2.718_281_828_459_045
const std.f64.NAN: f64 = std.f64.from_bits(0x7ff8_0000_0000_0000)
const std.f64.INFINITY: f64 = std.f64.from_bits(std.f64.INF)
const std.f64.NEG_INFINITY: f64 = std.f64.from_bits(0xfff0_0000_0000_0000)
const std.f64.EPSILON: f64 = std.f64.from_bits(0x3cb0_0000_0000_0000)
const std.f64.MAX: f64 = std.f64.from_bits(0x7fef_ffff_ffff_ffff)
const std.f64.MIN: f64 = std.f64.from_bits(0xffef_ffff_ffff_ffff)
const std.f64.MIN_POSITIVE: f64 = std.f64.from_bits(0x0010_0000_0000_0000)
const std.f32.PI: f32 = 3.141_592_7
const std.f32.TAU: f32 = 6.283_185_5
const std.f32.HALF_PI: f32 = 1.570_796_4
const std.f32.INV_PI: f32 = 0.318_309_87
const std.f32.E: f32 = 2.718_281_7
const std.f32.NAN: f32 = std.f32.from_bits(0x7fc0_0000)
const std.f32.INFINITY: f32 = std.f32.from_bits(std.f32.INF)
const std.f32.NEG_INFINITY: f32 = std.f32.from_bits(0xff80_0000)
const std.f32.EPSILON: f32 = std.f32.from_bits(0x3400_0000)
const std.f32.MAX: f32 = std.f32.from_bits(0x7f7f_ffff)
const std.f32.MIN: f32 = std.f32.from_bits(0xff7f_ffff)
const std.f32.MIN_POSITIVE: f32 = std.f32.from_bits(0x0080_0000)
fn std.f32.copysign(x: f32, y: f32) -> f32
fn std.f64.copysign(x: f64, y: f64) -> f64
fn std.f32.is_nan(x: f32) -> bool
fn std.f32.is_infinite(x: f32) -> bool
fn std.f32.is_finite(x: f32) -> bool
fn std.f64.is_nan(x: f64) -> bool
fn std.f64.is_infinite(x: f64) -> bool
fn std.f64.is_finite(x: f64) -> bool
fn std.f32.min(a: f32, b: f32) -> f32
fn std.f32.max(a: f32, b: f32) -> f32
fn std.f64.min(a: f64, b: f64) -> f64
fn std.f64.max(a: f64, b: f64) -> f64
fn std.f32.minimum(a: f32, b: f32) -> f32
fn std.f32.maximum(a: f32, b: f32) -> f32
fn std.f64.minimum(a: f64, b: f64) -> f64
fn std.f64.maximum(a: f64, b: f64) -> f64
fn std.f32.clamp(x: f32, lo: f32, hi: f32) -> f32 requires lo <= hi
fn std.f64.clamp(x: f64, lo: f64, hi: f64) -> f64 requires lo <= hi
fn std.f32.fma(a: f32, b: f32, c: f32) -> f32
fn std.f64.fma(a: f64, b: f64, c: f64) -> f64
fn std.f32.lerp(a: f32, b: f32, t: f32) -> f32
fn std.f64.lerp(a: f64, b: f64, t: f64) -> f64
fn std.f32.smoothstep(edge0: f32, edge1: f32, x: f32) -> f32
fn std.f64.smoothstep(edge0: f64, edge1: f64, x: f64) -> f64
fn std.f32.signum(x: f32) -> f32
fn std.f64.signum(x: f64) -> f64
fn std.f32.rem_euclid(x: f32, rhs: f32) -> f32
fn std.f64.rem_euclid(x: f64, rhs: f64) -> f64
fn std.f64.atan(x: f64) -> f64
fn std.f64.asin(x: f64) -> f64
fn std.f64.acos(x: f64) -> f64
fn std.f64.hypot(x: f64, y: f64) -> f64
fn std.f64.atan2(y: f64, x: f64) -> f64
fn std.f32.atan(x: f32) -> f32
fn std.f32.asin(x: f32) -> f32
fn std.f32.acos(x: f32) -> f32
fn std.f32.hypot(x: f32, y: f32) -> f32
fn std.f32.atan2(y: f32, x: f32) -> f32
fn std.f32.exp(x: f32) -> f32
fn std.f32.exp2(x: f32) -> f32
fn std.f64.exp(x: f64) -> f64
fn std.f64.exp2(x: f64) -> f64
fn std.f64.expm1(x: f64) -> f64
fn std.f64.tanh(x: f64) -> f64
fn std.f64.sinh(x: f64) -> f64
fn std.f64.cosh(x: f64) -> f64
fn std.f64.ln(x: f64) -> f64
fn std.f64.log1p(x: f64) -> f64
fn std.f64.log2(x: f64) -> f64
fn std.f64.log10(x: f64) -> f64
fn std.f64.pow(x: f64, y: f64) -> f64
fn std.f64.cbrt(x: f64) -> f64
fn std.f32.pow(x: f32, y: f32) -> f32
fn std.f32.ln(x: f32) -> f32
fn std.f32.log2(x: f32) -> f32
fn std.f32.log10(x: f32) -> f32
fn std.f32.expm1(x: f32) -> f32
fn std.f32.tanh(x: f32) -> f32
fn std.f32.log1p(x: f32) -> f32
fn std.f32.sinh(x: f32) -> f32
fn std.f32.cosh(x: f32) -> f32
fn std.f32.cbrt(x: f32) -> f32
fn std.f32.floor(x: f32) -> f32 = @intrinsic("f32_floor")
fn std.f32.ceil(x: f32) -> f32 = @intrinsic("f32_ceil")
fn std.f32.round(x: f32) -> f32
fn std.f32.round_ties_even(x: f32) -> f32
fn std.f32.trunc(x: f32) -> f32 = @intrinsic("f32_trunc")
fn std.f32.fract(x: f32) -> f32
fn std.f64.trunc(x: f64) -> f64 = @intrinsic("f64_trunc")
fn std.f64.fract(x: f64) -> f64
fn std.f64.floor(x: f64) -> f64 = @intrinsic("f64_floor")
fn std.f64.ceil(x: f64) -> f64 = @intrinsic("f64_ceil")
fn std.f64.round(x: f64) -> f64
fn std.f64.round_ties_even(x: f64) -> f64
fn std.f64.erf(x: f64) -> f64
fn std.f64.erfc(x: f64) -> f64
fn std.f32.erf(x: f32) -> f32
fn std.f32.erfc(x: f32) -> f32
fn std.f32.sin(x: f32) -> f32
fn std.f32.cos(x: f32) -> f32
fn std.f32.sin_cos(x: f32) -> (f32, f32)
fn std.f64.sin(x: f64) -> f64
fn std.f64.cos(x: f64) -> f64
fn std.f64.sin_cos(x: f64) -> (f64, f64)
fn std.f64.tan(x: f64) -> f64
fn std.f32.tan(x: f32) -> f32
service std.mem.Arena
fn std.mem.size_of<T: ?Discard>() -> u64 = @intrinsic("size_of")
fn std.mem.align_of<T: ?Discard>() -> u64 = @intrinsic("align_of")
fn std.mem.same_type<A: ?Discard, B: ?Discard>() -> bool
fn std.mem.volatile_zero(mut bytes: [u8]) = @intrinsic("volatile_zero_bytes")
fn std.mem.volatile_zero_slice<T: std.mem.Zeroable + std.Copy + std.Storable>(mut values: [T]) = @intrinsic("volatile_zero_slice")
fn std.mem.replace<T: std.Storable + ?Discard>(mut place: T, move value: T) -> T
fn std.mem.swap<T: std.Storable + ?Discard>(mut a: T, mut b: T)
fn std.mem.take<T: std.Default + std.Storable + ?Discard>(mut place: T) -> T
fn std.mem.trim_heap() -> bool
struct std.Box<T> { .. }
fn std.Box.new<T>(move value: T) -> std.Box<T>
fn std.Box.is_empty<T>(b: std.Box<T>) -> bool
fn std.Box.view_of<T>(b: std.Box<T>) -> [T] from { b }
fn std.Box.view_of_mut<T>(mut b: std.Box<T>) -> [T] from { b }
fn std.Box.get<T: std.Clone>(b: std.Box<T>) -> T
fn std.Box.view<T>(b: std.Box<T>) -> view T from { b }
fn std.Box.set<T>(mut b: std.Box<T>, move value: T)
fn std.Box.take<T>(mut b: std.Box<T>) -> T
impl<T: std.Eq> std.Eq for std.Box<T>
impl<T: std.Ord> std.Ord for std.Box<T>
impl<T: std.Hash> std.Hash for std.Box<T>
impl<T: std.Show> std.Show for std.Box<T>
fn std.buf.view_of<T: ?Discard>(b: buf<T>) -> [T]
fn std.Vec.view_of<T: ?Discard>(v: std.Vec<T>) -> [T]
fn std.buf.view_of_mut<T>(mut b: buf<T>) -> [T]
fn std.Vec.view_of_mut<T>(mut v: std.Vec<T>) -> [T]
linear struct std.ReadMap { .. }
fn std.ReadMap.empty() -> std.ReadMap
fn std.ReadMap.from_bytes(move mem: std.bytes.Bytes) -> std.ReadMap
fn std.ReadMap.from_vec(bytes: Vec<u8>) -> std.ReadMap
fn std.ReadMap.len(m: std.ReadMap) -> u64
fn std.ReadMap.view_of(m: std.ReadMap) -> [u8]
fn std.ReadMap.byte(m: std.ReadMap, at: u64) -> Option<u8>
fn std.ReadMap.read_slice(m: std.ReadMap, off: u64, len: u64, mut buf: [u8]) -> u64
fn std.ReadMap.read_into(m: std.ReadMap, off: u64, mut buf: [u8]) -> bool
fn std.ReadMap.read_le(m: std.ReadMap, off: u64, width: u64) -> u64
enum std.MmapAdvice { Normal, Random, Sequential, WillNeed, DontNeed }
fn std.ReadMap.advise(m: std.ReadMap, advice: std.MmapAdvice) fails { std.os.Errno }
fn std.ReadMap.close(move m: std.ReadMap) fails { std.os.Errno }
enum std.MmapTableError { Truncated { have: u64, need: u64 }, BadMagic, UnsupportedVersion { version: u32 }, BadReserved { value: u64 }, TooManyEntries { count: u64 }, SizeMismatch { have: u64, expected: u64 }, BadFanout { bucket: u64 }, BadOffsets, ChecksumMismatch, DuplicateKey { index: u64 } }
struct std.MmapTableHeader { count: u64, keys_off: u64, offsets_off: u64, values_off: u64, values_len: u64, total_len: u64 }
struct std.MmapTableValue { index: u64, off: u64, len: u64 }
enum std.MmapTableBacking { Mapped { rv: std.rt.ReadView }, Mem { bytes: std.bytes.Bytes } }
fn std.MmapTableBacking.from_map(move m: std.ReadMap) -> std.MmapTableBacking
linear struct std.MmapTable { header: std.MmapTableHeader, .. }
struct std.MmapTableBuilder { keys: Vec<[u8; 32]>, val_offs: Vec<u64>, val_lens: Vec<u64>, val_data: std.bytes.Bytes }
fn std.mmap_table.open_slice(bytes: [u8]) -> std.MmapTableHeader fails { std.MmapTableError }
fn std.mmap_table.verify_slice(bytes: [u8], hdr: std.MmapTableHeader) fails { std.MmapTableError }
fn std.mmap_table.lookup_slice(bytes: [u8], hdr: std.MmapTableHeader, key: [u8; 32],) -> Option<std.MmapTableValue>
fn std.MmapTable.open_bytes(move bytes: std.bytes.Bytes) -> std.MmapTable fails { std.MmapTableError }
fn std.MmapTable.mapped_len(v: std.MmapTable) -> Option<u64>
fn std.MmapTable.open_map(move map: std.ReadMap) -> std.MmapTable fails { std.MmapTableError }
fn std.MmapTable.open_file(path: str) -> std.MmapTable needs { std.os.Libc } fails { std.os.Errno, std.MmapTableError }
fn std.MmapTable.close(move v: std.MmapTable) fails { std.os.Errno }
fn std.MmapTable.len(v: std.MmapTable) -> u64
fn std.MmapTable.header(v: std.MmapTable) -> std.MmapTableHeader
fn std.MmapTable.verify_checksum(v: std.MmapTable) fails { std.MmapTableError }
fn std.MmapTable.lookup(v: std.MmapTable, key: [u8; 32]) -> Option<std.MmapTableValue>
fn std.MmapTable.contains(v: std.MmapTable, key: [u8; 32]) -> bool
fn std.MmapTable.read_le(v: std.MmapTable, val: std.MmapTableValue, rel: u64, width: u64,) -> Option<u64>
fn std.MmapTable.read_u32_le(v: std.MmapTable, val: std.MmapTableValue, rel: u64) -> Option<u32>
fn std.MmapTable.read_u64_le(v: std.MmapTable, val: std.MmapTableValue, rel: u64) -> Option<u64>
fn std.MmapTable.read_into(v: std.MmapTable, val: std.MmapTableValue, mut dst: [u8]) -> bool
fn std.MmapTable.read_bytes(v: std.MmapTable, val: std.MmapTableValue) -> Vec<u8>
fn std.MmapTable.lookup_u64(v: std.MmapTable, key: [u8; 32]) -> Option<u64>
fn std.MmapTable.lookup_hash(v: std.MmapTable, key: [u8; 32]) -> Option<[u8; 32]>
fn std.MmapTable.key_at(v: std.MmapTable, index: u64) -> Option<[u8; 32]>
fn std.MmapTable.value_at(v: std.MmapTable, index: u64) -> Option<std.MmapTableValue>
fn std.MmapTableBuilder.new() -> std.MmapTableBuilder
fn std.MmapTableBuilder.len(b: std.MmapTableBuilder) -> u64
fn std.MmapTableBuilder.add(mut b: std.MmapTableBuilder, key: [u8; 32], value: [u8])
fn std.MmapTableBuilder.add_u64(mut b: std.MmapTableBuilder, key: [u8; 32], value: u64)
fn std.MmapTableBuilder.add_hash(mut b: std.MmapTableBuilder, key: [u8; 32], value: [u8; 32])
fn std.MmapTableBuilder.finish(b: std.MmapTableBuilder) -> std.bytes.Bytes fails { std.MmapTableError }
trait std.mem.Zeroable
impl std.mem.Zeroable for u8
impl std.mem.Zeroable for u16
impl std.mem.Zeroable for u32
impl std.mem.Zeroable for u64
impl std.mem.Zeroable for i8
impl std.mem.Zeroable for i16
impl std.mem.Zeroable for i32
impl std.mem.Zeroable for i64
impl std.mem.Zeroable for f16
impl std.mem.Zeroable for f32
impl std.mem.Zeroable for f64
impl std.mem.Zeroable for bool
struct std.meta.Def { id: u64 }
struct std.meta.Ty { id: u64 }
struct std.meta.Pat { id: u64 }
struct std.meta.Expr { id: u64 }
enum std.meta.Scalar { U8, U16, U32, U64, I8, I16, I32, I64, F32, F64, F16, Bool }
impl std.Eq for std.meta.Scalar
impl bind.Pack for std.meta.Scalar
enum std.meta.Convention { Read, Inout, Move }
enum std.meta.TextForm { String, Substring }
enum std.meta.Literal { Unit, Bool { value: bool }, U8 { value: u8 }, U16 { value: u16 }, U32 { value: u32 }, U64 { value: u64 }, I8 { value: i8 }, I16 { value: i16 }, I32 { value: i32 }, I64 { value: i64 }, F32 { bits: u32 }, F64 { bits: u64 }, Float { bits: u64 }, Int { high: i64, low: u64 }, Char { code: u32 }, Str { value: str } }
struct std.meta.ClosureParam { name: str, binder: std.meta.Binder }
enum std.meta.Escaping { Result, Param { index: u32 } }
enum std.meta.Selection { Value, Place, Slots }
enum std.meta.FromStep { Field { name: str }, Position { index: u32 }, Element, Rest, Repeat { steps: std.Vec<std.meta.FromStep> } }
struct std.meta.Source { selection: std.meta.Selection, param: u32, steps: std.Vec<std.meta.FromStep> }
struct std.meta.FromRow { root: std.meta.Escaping, origins: std.Vec<std.meta.Source> }
struct std.meta.FromClause { rows: std.Vec<std.meta.FromRow> }
enum std.meta.Default { Required, Computed, Literal { value: std.meta.Literal } }
struct std.meta.Field { name: str, ty: std.meta.Ty, born: str, attrs: std.Vec<std.meta.AttrArg>, refined: std.Option<std.meta.Refined>, default: std.meta.Default = std.meta.Default.Required, doc: str = "", private: bool = false }
struct std.meta.Refined { base: std.meta.Ty, name: str, rule: str, holds: std.meta.Def }
struct std.meta.Variant { name: str, fields: std.Vec<std.meta.Field>, attrs: std.Vec<std.meta.AttrArg>, doc: str = "", positional: bool = false, private: bool = false }
struct std.meta.AttrArg { key: str, value: std.meta.AttrValue }
enum std.meta.AttrValue { Bool { value: bool }, Int { value: i64 }, Str { value: str }, Fn { def: std.meta.Def }, Variant { name: str } }
const std.meta.MAX_ATTR_TEXT_BYTES: u64 = 65536u64
struct std.meta.ParamSig { name: str, ty: std.meta.Ty, convention: std.meta.Convention, attrs: std.Vec<std.meta.AttrArg>, refined: std.Option<std.meta.Refined> }
struct std.meta.FnSig { name: str, params: std.Vec<std.meta.ParamSig>, return_type: std.meta.Ty, fails: std.Vec<std.meta.Def>, needs: std.Vec<std.meta.Def>, export_name: std.Option<str> = std.Option.None }
struct std.meta.Attr { by: std.meta.Def, args: std.Vec<std.meta.AttrArg> }
struct std.meta.OpSig { sig: std.meta.FnSig, suspends: bool, attrs: std.Vec<std.meta.Attr>, doc: str, symbol: std.Option<str> = std.Option.None, variadic_from: std.Option<u32> = .None, ptr_params: std.Vec<u32> = [] }
struct std.meta.Mount { name: str, service: std.meta.Def, attrs: std.Vec<std.meta.Attr> }
enum std.meta.DefShape { Struct { linear: bool, fields: std.Vec<std.meta.Field> }, Enum { linear: bool, variants: std.Vec<std.meta.Variant> }, Trait { fns: std.Vec<std.meta.FnSig> }, Fn { sig: std.meta.FnSig, doc: str }, Other, Service { ops: std.Vec<std.meta.OpSig>, mounts: std.Vec<std.meta.Mount>, attrs: std.Vec<std.meta.Attr>, doc: str }, Refined { refined: std.meta.Refined } }
struct std.meta.DefInfo { name: str, has_origin: bool, shape: std.meta.DefShape, path: str, generic_path: str, type_args: std.Vec<std.meta.Ty>, doc: str = "" }
struct std.meta.Schema { target: std.meta.Def, trait_def: std.meta.Def, defs: std.Vec<std.meta.DefInfo>, types: std.Vec<std.meta.TyNode>, implemented: std.Vec<std.meta.Ty>, uses: std.Vec<std.meta.Def>, layouts: std.Vec<std.meta.Layout> = [], def_attrs: std.Vec<std.Vec<std.meta.AttrArg>> = [] }
enum std.meta.Repr { Default, C { nopad: bool }, Transparent, Int { int: std.meta.Scalar }, CInt { int: std.meta.Scalar } }
struct std.meta.Layout { repr: std.meta.Repr, align: u32, fields: std.Vec<u32> }
fn std.meta.layout(s: std.meta.Schema, def: std.meta.Def) -> std.meta.Layout
fn std.meta.def_attrs(s: std.meta.Schema, def: std.meta.Def) -> std.Vec<std.meta.AttrArg>
struct std.meta.PatField { name: str, pat: std.meta.Pat }
enum std.meta.BinOp { Add, Sub, Mul, Div, Rem, BitAnd, BitOr, BitXor, Shl, Shr, And, Or, Eq, Ne, Lt, Le, Gt, Ge }
impl std.Eq for std.meta.BinOp
impl bind.Pack for std.meta.BinOp
enum std.meta.UnOp { Neg, Not, BitNot }
impl std.Eq for std.meta.UnOp
impl bind.Pack for std.meta.UnOp
struct std.meta.FieldInit { name: str, value: std.meta.Expr }
struct std.meta.LoopInit { name: str, ty: std.meta.Ty, value: std.meta.Expr }
enum std.meta.BufOp { New, Len, Push, Pop, Get }
enum std.meta.OverflowMode { Default, Trap, Wrap }
impl bind.Pack for std.meta.OverflowMode
struct std.meta.ImplFn { name: str, overflow: std.meta.OverflowMode, body: std.meta.Expr, always_inline: bool = false }
struct std.meta.ForwardAttr { owner: std.meta.Def, keep: std.Vec<str> = [], refuse: std.Vec<str> = [] }
struct std.meta.StructField { name: str, ty: std.meta.Ty, attrs: std.Vec<std.meta.Attr> = [], private: bool = false, default: std.Option<std.meta.Expr> = std.Option.None, source_field: std.Option<str> = std.Option.None }
enum std.meta.Item { Layer { name: str, params: std.Vec<std.meta.ParamSig>, needs: std.Vec<std.meta.Ty>, ops: std.Vec<std.meta.ImplFn>, target: std.Option<std.meta.Def> = std.Option.None, }, Fn { name: str, params: std.Vec<std.meta.ParamSig>, return_type: std.meta.Ty, needs: std.Vec<std.meta.Ty>, overflow: std.meta.OverflowMode, body: std.meta.Expr, }, Type { name: str, linear: bool, variants: std.Vec<std.meta.Variant>, }, Struct { name: str, linear: bool = false, inherit_copy: bool = false, fields: std.Vec<std.meta.StructField>, attrs: std.Vec<std.meta.Attr> = [], forward_attrs: std.Vec<std.meta.ForwardAttr> = [], }, Impl { trait_def: std.meta.Def, self_type: std.meta.Ty, fns: std.Vec<std.meta.ImplFn>, }, Const { name: str, ty: std.meta.Ty, value: std.meta.Expr, } }
const std.meta.EMITTED_DEF_BIT: u64 = 0x8000_0000_0000_0000u64
const std.meta.BUILTIN_CLONE_DEF_ID: u64 = std.u64.MAX
fn std.meta.emitted_def(item: u64) -> std.meta.Def requires item < std.meta.EMITTED_DEF_BIT - 1
fn std.meta.emitted_def_index(d: std.meta.Def) -> std.Option<u64>
enum std.meta.DerivePlan { Emit { types: std.Vec<std.meta.TyNode>, pats: std.Vec<std.meta.PatNode>, exprs: std.Vec<std.meta.ExprNode>, fns: std.Vec<std.meta.ImplFn>, }, Refuse { field: str, reason: str, }, Define { types: std.Vec<std.meta.TyNode>, pats: std.Vec<std.meta.PatNode>, exprs: std.Vec<std.meta.ExprNode>, params: std.Vec<std.meta.ParamSig>, return_type: std.meta.Ty, overflow: std.meta.OverflowMode, body: std.meta.Expr, }, Items { types: std.Vec<std.meta.TyNode>, pats: std.Vec<std.meta.PatNode>, exprs: std.Vec<std.meta.ExprNode>, items: std.Vec<std.meta.Item>, } }
struct std.meta.Builder { types: std.Vec<std.meta.TyNode>, pats: std.Vec<std.meta.PatNode>, exprs: std.Vec<std.meta.ExprNode> }
enum std.meta.Step { Let { name: str, ty: std.meta.Ty, value: std.meta.Expr }, Do { expr: std.meta.Expr } }
struct std.meta.Refused { field: str, reason: str }
fn std.meta.builder(s: std.meta.Schema) -> std.meta.Builder
fn std.meta.emit(b: std.meta.Builder, fns: std.Vec<std.meta.ImplFn>) -> std.meta.DerivePlan
fn std.meta.emit_one(b: std.meta.Builder, name: str, overflow: std.meta.OverflowMode, body: std.meta.Expr,) -> std.meta.DerivePlan
fn std.meta.define(b: std.meta.Builder, params: std.Vec<std.meta.ParamSig>, return_type: std.meta.Ty, body: std.meta.Expr,) -> std.meta.DerivePlan
fn std.meta.items(b: std.meta.Builder, items: std.Vec<std.meta.Item>) -> std.meta.DerivePlan
fn std.meta.push_ty(mut b: std.meta.Builder, node: std.meta.TyNode) -> std.meta.Ty
fn std.meta.u64_ty(mut b: std.meta.Builder) -> std.meta.Ty
fn std.meta.push_pat(mut b: std.meta.Builder, node: std.meta.PatNode) -> std.meta.Pat
fn std.meta.push_expr(mut b: std.meta.Builder, node: std.meta.ExprNode) -> std.meta.Expr
fn std.meta.unit(mut b: std.meta.Builder) -> std.meta.Expr
fn std.meta.quote_site(mut b: std.meta.Builder, expr: std.meta.Expr, site: str) -> std.meta.Expr
fn std.meta.quote_read(mut b: std.meta.Builder, slot: std.meta.Expr) -> std.meta.Expr
fn std.meta.quote_let(mut b: std.meta.Builder, slot: std.meta.Expr, ty: std.meta.Ty, value: std.meta.Expr, body: std.meta.Expr) -> std.meta.Expr
fn std.meta.quote_record(mut b: std.meta.Builder, ty: std.meta.Def, fields: std.Vec<std.meta.FieldInit>) -> std.meta.Expr
fn std.meta.attr(attrs: Vec<std.meta.AttrArg>, key: str) -> Option<std.meta.AttrValue> fails { std.meta.Refused }
fn std.meta.attr_bool(attrs: Vec<std.meta.AttrArg>, key: str) -> bool fails { std.meta.Refused }
fn std.meta.attr_int(attrs: Vec<std.meta.AttrArg>, key: str, default: i64) -> i64 fails { std.meta.Refused }
fn std.meta.attr_str(attrs: Vec<std.meta.AttrArg>, key: str, default: str) -> str fails { std.meta.Refused }
fn std.meta.has_attr(attrs: Vec<std.meta.AttrArg>, key: str) -> bool fails { std.meta.Refused }
fn std.meta.attr_fn(attrs: Vec<std.meta.AttrArg>, key: str) -> Option<std.meta.Def> fails { std.meta.Refused }
fn std.meta.attr_variant(attrs: Vec<std.meta.AttrArg>, key: str) -> Option<str> fails { std.meta.Refused }
fn std.meta.fn_call(mut b: std.meta.Builder, f: std.meta.Def, args: Vec<std.meta.CallArg>,) -> std.meta.Expr
fn std.meta.call_or_override(mut b: std.meta.Builder, attrs: Vec<std.meta.AttrArg>, trait_def: std.meta.Def, member: str, self_ty: Option<std.meta.Ty>, args: Vec<std.meta.CallArg>,) -> std.meta.Expr fails { std.meta.Refused }
fn std.meta.bool_lit(mut b: std.meta.Builder, value: bool) -> std.meta.Expr
fn std.meta.uint_lit(mut b: std.meta.Builder, value: u64) -> std.meta.Expr
fn std.meta.u64_lit(mut b: std.meta.Builder, value: u64) -> std.meta.Expr
fn std.meta.str_lit(mut b: std.meta.Builder, value: str) -> std.meta.Expr
fn std.meta.param(mut b: std.meta.Builder, index: u32) -> std.meta.Expr
fn std.meta.read_arg(value: std.meta.Expr) -> std.meta.CallArg
fn std.meta.inout_arg(value: std.meta.Expr) -> std.meta.CallArg
fn std.meta.local(mut b: std.meta.Builder, name: str) -> std.meta.Expr
fn std.meta.field_expr(mut b: std.meta.Builder, base: std.meta.Expr, field: str) -> std.meta.Expr
fn std.meta.bin(mut b: std.meta.Builder, op: std.meta.BinOp, lhs: std.meta.Expr, rhs: std.meta.Expr,) -> std.meta.Expr
fn std.meta.eq_local_uint(mut b: std.meta.Builder, name: str, val: u64) -> std.meta.Expr
fn std.meta.let_expr(mut b: std.meta.Builder, name: str, ty: std.meta.Ty, value: std.meta.Expr, body: std.meta.Expr,) -> std.meta.Expr
fn std.meta.if_expr(mut b: std.meta.Builder, cond: std.meta.Expr, then_branch: std.meta.Expr, else_branch: std.meta.Expr,) -> std.meta.Expr
fn std.meta.block_stmts(mut b: std.meta.Builder, stmts: std.Vec<std.meta.Expr>) -> std.meta.Expr
fn std.meta.block_tail(mut b: std.meta.Builder, stmts: std.Vec<std.meta.Expr>, tail: std.meta.Expr,) -> std.meta.Expr
fn std.meta.wild_pat(mut b: std.meta.Builder) -> std.meta.Pat
fn std.meta.bind_pat(mut b: std.meta.Builder, name: str) -> std.meta.Pat
fn std.meta.str_pat(mut b: std.meta.Builder, value: str) -> std.meta.Pat
fn std.meta.arm(mut b: std.meta.Builder, pat: std.meta.Pat, body: std.meta.Expr) -> std.meta.MatchArm
fn std.meta.match_expr(mut b: std.meta.Builder, scrutinee: std.meta.Expr, arms: std.Vec<std.meta.MatchArm>,) -> std.meta.Expr
fn std.meta.trait_call(mut b: std.meta.Builder, trait_def: std.meta.Def, member: str, args: std.Vec<std.meta.CallArg>,) -> std.meta.Expr
fn std.meta.trait_call_typed(mut b: std.meta.Builder, trait_def: std.meta.Def, member: str, type_args: std.Vec<std.meta.Ty>, args: std.Vec<std.meta.CallArg>,) -> std.meta.Expr
fn std.meta.copy_expr(mut b: std.meta.Builder, value: std.meta.Expr) -> std.meta.Expr
fn std.meta.enum_unit(mut b: std.meta.Builder, ty: std.meta.Def, variant: str) -> std.meta.Expr
fn std.meta.seq(mut b: std.meta.Builder, steps: std.Vec<std.meta.Step>, tail: std.meta.Expr,) -> std.meta.Expr
fn std.meta.numbered(prefix: str, i: u64) -> str
fn std.meta.def_info(s: std.meta.Schema, d: std.meta.Def) -> std.meta.DefInfo
fn std.meta.instantiated_shape(mut b: std.meta.Builder, s: std.meta.Schema, def: std.meta.Def, args: std.Vec<std.meta.Ty>) -> std.meta.DefShape
struct std.meta.Stack { name: str, elem: std.meta.Ty }
fn std.meta.job_stack(mut b: std.meta.Builder) -> std.meta.Stack
fn std.meta.job_push(mut b: std.meta.Builder, pc: std.meta.Expr, flag: bool) -> std.meta.Expr
fn std.meta.job_pop(mut b: std.meta.Builder, pc: str, flag: str, body: std.meta.Expr) -> std.meta.Expr
fn std.meta.stack_local(mut b: std.meta.Builder, s: std.meta.Stack, body: std.meta.Expr) -> std.meta.Expr
fn std.meta.stack_append(mut b: std.meta.Builder, s: std.meta.Stack, val: std.meta.Expr) -> std.meta.Expr
fn std.meta.stack_pop(mut b: std.meta.Builder, s: std.meta.Stack) -> std.meta.Expr
fn std.meta.stack_empty(mut b: std.meta.Builder, s: std.meta.Stack) -> std.meta.Expr
fn std.meta.tuple_bind(mut b: std.meta.Builder, names: std.Vec<str>, scrut: std.meta.Expr, body: std.meta.Expr) -> std.meta.Expr
fn std.meta.Schema.fields(s: std.meta.Schema) -> std.Vec<std.meta.Field>
fn std.meta.Schema.variants(s: std.meta.Schema) -> std.Vec<std.meta.Variant>
fn std.meta.is_instance(s: std.meta.Schema, ty: std.meta.Ty, generic_path: str, arity: u64) -> bool
fn std.meta.instance_item(s: std.meta.Schema, ty: std.meta.Ty, generic_path: str) -> std.Option<std.meta.Ty>
fn std.meta.ty_node(s: std.meta.Schema, t: std.meta.Ty) -> std.meta.TyNode
fn std.meta.is_self(s: std.meta.Schema, t: std.meta.Ty) -> bool
fn std.meta.is_str(s: std.meta.Schema, t: std.meta.Ty) -> bool
fn std.meta.is_u64(s: std.meta.Schema, t: std.meta.Ty) -> bool
fn std.meta.is_read(c: std.meta.Convention) -> bool
fn std.meta.is_inout(c: std.meta.Convention) -> bool
enum std.meta.Operand { Field { param: u32, field: str }, Local { name: str } }
fn std.meta.read_op(mut b: std.meta.Builder, op: std.meta.Operand) -> std.meta.Expr
fn std.meta.check_target_non_linear(s: std.meta.Schema) fails { std.meta.Refused }
fn std.meta.trait_fns(s: std.meta.Schema) -> std.Vec<std.meta.FnSig> fails { std.meta.Refused }
fn std.meta.has_impl(s: std.meta.Schema, ty: std.meta.Ty) -> bool
fn std.meta.refined_what(r: std.meta.Refined) -> str
fn std.meta.field_self(f: std.meta.Field) -> std.Option<std.meta.Ty>
fn std.meta.type_args_of(self_ty: std.Option<std.meta.Ty>) -> std.Vec<std.meta.Ty>
fn std.meta.holds(mut b: std.meta.Builder, r: std.meta.Refined, value: std.meta.Expr,) -> std.meta.Expr
fn std.meta.refined_value(mut b: std.meta.Builder, ty: std.meta.Def, value: std.meta.Expr,) -> std.meta.Expr
fn std.meta.refine_guard(mut b: std.meta.Builder, raw: str, refined_def: std.meta.Def, r: std.meta.Refined, read: std.meta.Expr, fail: std.meta.Expr,) -> std.meta.Expr
fn std.meta.takes_part(s: std.meta.Schema, f: std.meta.Field,) -> bool fails { std.meta.Refused }
fn std.meta.variant_bind_pat(mut b: std.meta.Builder, ty: std.meta.Def, variant: str, side: str, fields: std.Vec<std.meta.Field>,) -> std.meta.Pat
fn std.meta.struct_ops(param: u32, fields: std.Vec<std.meta.Field>) -> std.Vec<std.meta.Operand>
fn std.meta.local_ops(side: str, fields: std.Vec<std.meta.Field>) -> std.Vec<std.meta.Operand>
fn std.meta.derive_eq(s: std.meta.Schema) -> std.meta.DerivePlan
fn std.meta.derive_ord(s: std.meta.Schema) -> std.meta.DerivePlan
fn std.meta.derive_hash(s: std.meta.Schema) -> std.meta.DerivePlan
fn std.meta.derive_default(s: std.meta.Schema) -> std.meta.DerivePlan
fn std.meta.derive_show(s: std.meta.Schema) -> std.meta.DerivePlan
enum std.meta.TagAnswer { Eq, Ord { ordering: std.meta.Def } }
fn std.meta.derive_dispatch(s: std.meta.Schema) -> std.meta.DerivePlan fails { std.meta.Refused }
fn std.meta.derive_json(s: std.meta.Schema) -> std.meta.DerivePlan
fn std.meta.derive_json_schema(s: std.meta.Schema) -> std.meta.DerivePlan fails { std.meta.Refused }
trait std.Name
fn std.Name.name(x: Self) -> str from {}
struct std.NameAttrs { text: str = "" }
fn std.meta.derive_name(s: std.meta.Schema) -> std.meta.DerivePlan
trait std.FromName
fn std.FromName.from_name(text: str) -> std.Option<Self> from {}
trait std.Variants
fn std.Variants.count() -> u64
fn std.Variants.at(index: u64) -> std.Option<Self>
fn std.Variants.values() -> std.Vec<Self>
trait std.EnumTag
fn std.EnumTag.tag(x: Self) -> u64
trait std.Enum
fn std.meta.derive_from_name(s: std.meta.Schema) -> std.meta.DerivePlan
fn std.meta.derive_variants(s: std.meta.Schema) -> std.meta.DerivePlan
fn std.meta.derive_enum_tag(s: std.meta.Schema) -> std.meta.DerivePlan
enum std.meta.TyNode { Unit, Bool, Scalar { kind: std.meta.Scalar }, Str, Named { def: std.meta.Def, args: Vec<std.meta.Ty> }, Slice { elem: std.meta.Ty }, Array { len: u32, elem: std.meta.Ty }, Tuple { items: Vec<std.meta.Ty> }, Variant { target: std.meta.Def, variant: str }, Closure { ty: std.meta.ClosureType }, Param { index: u32 }, Buf { elem: std.meta.Ty }, Any { target: std.meta.Def }, Fn { ty: std.meta.FnType }, Simd { lane: std.meta.Scalar, width: u32 }, View { elem: std.meta.Ty }, Mut { elem: std.meta.Ty }, Text { form: std.meta.TextForm }, SelfType, Other, Emitted { item: u64 }, ClosureFrom { ty: std.meta.ClosureType, from: std.meta.FromClause } }
enum std.meta.Binder { View { ty: std.meta.Ty }, Mut { ty: std.meta.Ty }, Move { ty: std.meta.Ty } }
struct std.meta.ClosureType { params: Vec<std.meta.Binder>, ret: std.meta.Ty, forwards_fails: bool }
struct std.meta.FnType { from: std.meta.FromClause, params: Vec<std.meta.Binder>, ret: std.meta.Ty }
enum std.meta.ExprNode { Lit { lit: std.meta.Literal }, Local { name: str }, Def { target: std.meta.Def, type_args: Vec<std.meta.Ty> = [] }, Unary { op: std.meta.UnOp, operand: std.meta.Expr }, Binary { op: std.meta.BinOp, lhs: std.meta.Expr, rhs: std.meta.Expr }, Let { ty: std.meta.Ty, value: std.meta.Expr, name: str, body: std.meta.Expr }, Assign { place: std.meta.Expr, value: std.meta.Expr }, Block { stmts: Vec<std.meta.Expr>, has_tail: bool, tail: std.meta.Expr }, If { cond: std.meta.Expr, then_branch: std.meta.Expr, else_branch: std.meta.Expr }, Match { scrutinee: std.meta.Expr, arms: Vec<std.meta.MatchArm> }, TailLoop { inits: Vec<std.meta.LoopInit>, body: std.meta.Expr }, Recur { args: Vec<std.meta.Expr> }, Break { value: std.meta.Expr }, Region { body: std.meta.Expr }, Call { callee: std.meta.Def, type_args: Vec<std.meta.Ty>, has_member: bool, member: str, args: Vec<std.meta.CallArg> }, StructInit { ty: std.meta.Def, type_args: Vec<std.meta.Ty>, fields: Vec<std.meta.FieldInit> }, EnumInit { ty: std.meta.Def, type_args: Vec<std.meta.Ty>, variant: str, fields: Vec<std.meta.FieldInit> }, Field { field: str, base: std.meta.Expr }, Index { base: std.meta.Expr, index: std.meta.Expr }, Tuple { items: Vec<std.meta.Expr> }, Hole { name: str, expected_type: std.meta.Ty }, ByteSlice { base: std.meta.Expr, start: std.meta.Expr, end: std.meta.Expr }, For { each: std.meta.ForExpr }, Fail { value: std.meta.Expr }, Propagate { value: std.meta.Expr }, Try { body: std.meta.Expr, arms: Vec<std.meta.MatchArm>, pass_on: bool }, StructUpdate { ty: std.meta.Def, type_args: Vec<std.meta.Ty>, fields: Vec<std.meta.FieldInit>, base: std.meta.Expr }, ProvideItems { items: Vec<std.meta.ProvideItem>, body: std.meta.Expr }, CallClosure { closure: str, args: Vec<std.meta.CallArg> }, Closure { closure: std.meta.Closure }, ArrayRepeat { len: u32, value: std.meta.Expr }, List { items: Vec<std.meta.ListItem>, clause: Option<std.meta.ListClause> }, Is { base: std.meta.Expr, pattern: std.meta.Pat }, Destructure { ty: std.meta.Ty, value: std.meta.Expr, else_body: Option<std.meta.Expr>, pattern: std.meta.Pat, body: std.meta.Expr }, Assert { service: std.meta.Def, cond: std.meta.Expr }, Scope { max_concurrency: Option<u64>, body: std.meta.Expr }, All { arms: Vec<std.meta.Expr> }, Race { arms: Vec<std.meta.Expr>, ok_only: bool = false }, Fork { body: std.meta.Expr }, Quote { quote: std.meta.Quote }, FailValue { value: std.meta.Expr, on_fail: std.meta.OnFail }, Quoted { expr: std.meta.Expr, site: str }, QuoteRead { slot: std.meta.Expr }, QuoteLet { slot: std.meta.Expr, ty: std.meta.Ty, value: std.meta.Expr, body: std.meta.Expr }, Unit, Bool { value: bool }, Int { value: i64 }, Uint { value: u64 }, LitU64 { value: u64 }, LitI64 { value: i64 }, Str { value: str }, Param { index: u32 }, Buffer { op: std.meta.BufOp, elem: std.meta.Ty, args: Vec<std.meta.Expr> }, Provide { services: Vec<std.meta.Def>, body: std.meta.Expr }, Return { value: std.meta.Expr }, Defer { action: std.meta.Expr, body: std.meta.Expr }, Errdefer { action: std.meta.Expr, body: std.meta.Expr }, Move { value: std.meta.Expr }, WithTimeout { duration_ty: std.meta.Def, timeout_ty: std.meta.Def, wait_fn: std.meta.Def, duration: std.meta.Expr, body: std.meta.Expr } }
enum std.meta.PatNode { Wildcard, Bind { name: str }, Lit { lit: std.meta.Literal }, Variant { ty: std.meta.Def, variant: str, fields: Vec<std.meta.PatField> }, Tuple { items: Vec<std.meta.Pat> }, Or { alts: Vec<std.meta.Pat> }, Slice { prefix: Vec<std.meta.Pat>, rest: Option<std.meta.SliceRest>, suffix: Vec<std.meta.Pat> }, Bool { value: bool }, U64 { value: u64 }, I64 { value: i64 }, Str { value: str }, Bare { name: str }, Struct { ty: std.meta.Def, fields: Vec<std.meta.PatField> }, Const { ty: std.meta.Def, name: str }, Range { lo: std.meta.Literal, hi: std.meta.Literal, inclusive: bool } }
enum std.meta.SliceRest { Skip, Bind { name: str } }
struct std.meta.MatchArm { pat: std.meta.Pat, has_guard: bool, guard: std.meta.Expr, body: std.meta.Expr }
struct std.meta.CallArg { convention: std.meta.Convention, value: std.meta.Expr }
enum std.meta.ProvideItem { Wiring { item: std.meta.CallArg }, Service { service: std.meta.Def, layer: std.meta.Expr } }
enum std.meta.ListItem { Value { expr: std.meta.Expr }, Keyed { key: std.meta.Expr, value: std.meta.Expr } }
struct std.meta.ListClause { ty: std.meta.Ty, source: std.meta.ForSource, binder: str, filter: Option<std.meta.Expr>, body: std.meta.ListItem }
struct std.meta.ForExpr { ty: std.meta.Ty, source: std.meta.ForSource, else_body: Option<std.meta.Expr>, binder: std.meta.Pat, body: std.meta.Expr }
enum std.meta.ForSource { Range { start: std.meta.Expr, end: std.meta.Expr }, Seq { access: std.meta.Convention, seq: std.meta.Expr } }
enum std.meta.ClosureSpelling { Pipe, Block }
struct std.meta.Closure { params: Vec<std.meta.ClosureParam>, ret: std.meta.Ty, fails: Vec<std.meta.Def>, body: std.meta.Expr, spelling: std.meta.ClosureSpelling }
struct std.meta.Quote { builder: str, builders: Vec<std.meta.Def>, tree: std.meta.QuoteTree }
enum std.meta.QuoteTree { Splice { expr: std.meta.Expr }, Lit { literal: std.meta.Literal }, Binary { op: std.meta.BinOp, lhs: std.meta.QuoteTree, rhs: std.meta.QuoteTree }, Field { base: std.meta.QuoteTree, field: std.meta.QuoteName }, Method { base: std.meta.QuoteTree, member: std.meta.QuoteName, args: std.meta.Expr }, Call { callee: std.meta.Expr, args: std.meta.Expr }, Record { ty: std.meta.Expr, fields: std.meta.Expr }, Block { stmts: std.meta.Expr }, Match { scrutinee: std.meta.QuoteTree, arms: std.meta.Expr }, Let { name: str, ty: std.meta.Expr, value: std.meta.QuoteTree, body: std.meta.QuoteTree }, Local { name: str } }
enum std.meta.QuoteName { Ident { name: str }, Splice { expr: std.meta.Expr } }
enum std.meta.OnFail { Default { fallback: std.meta.Expr }, Result { result: std.meta.Ty } }
fn std.meta.is_positional(fields: [std.meta.Field]) -> bool
fn std.meta.positional_variant(mut b: std.meta.Builder, target: std.meta.Def, variant: str, inits: Vec<std.meta.FieldInit>) -> std.meta.Expr
fn std.meta.has_unit_variants(variants: Vec<std.meta.Variant>, names: Vec<str>) -> bool
fn std.meta.has_type_param(s: std.meta.Schema, ty: std.meta.Ty) -> bool
fn std.meta.check_target_non_generic(s: std.meta.Schema, trait_name: str) fails { std.meta.Refused }
fn std.meta.read_jobs(mut b: std.meta.Builder) -> std.meta.Stack
fn std.meta.schedule_read(mut b: std.meta.Builder, pc: std.meta.Expr, returning: bool, label: std.meta.Expr,) -> std.meta.Expr
fn std.meta.self_value_stack(mut b: std.meta.Builder) -> std.meta.Stack
fn std.meta.read_walk(mut b: std.meta.Builder, step: std.meta.Expr, bad: std.meta.Expr,) -> std.meta.Expr
struct std.meta.ReadChild { name: str, pos: str, label: str, absent: std.meta.Expr }
fn std.meta.read_build(s: std.meta.Schema, mut b: std.meta.Builder, kids: Vec<std.meta.ReadChild>, record: std.meta.Expr,) -> std.meta.Expr fails { std.meta.Refused }
fn std.meta.declared_use(s: std.meta.Schema, path: str) -> std.meta.Def fails { std.meta.Refused }
enum std.meta.Zip { Eq, Ord { ordering: std.meta.Def } }
struct std.meta.Zipper { kind: std.meta.Zip, sig: std.meta.FnSig }
fn std.meta.target_field(s: std.meta.Schema, field: std.meta.Field) -> bool
fn std.meta.is_target_ty(s: std.meta.Schema, t: std.meta.Ty) -> bool
fn std.meta.named_ty(mut b: std.meta.Builder, def: std.meta.Def) -> std.meta.Ty
fn std.meta.recursive(s: std.meta.Schema) -> bool
fn std.meta.walks(s: std.meta.Schema) -> bool
fn std.meta.zip_walk(mut b: std.meta.Builder, s: std.meta.Schema, z: std.meta.Zipper, variants: std.Vec<std.meta.Variant>) -> std.meta.Expr fails { std.meta.Refused }
fn std.mime.from_extension(ext: str) -> Option<str> from {}
fn std.mime.from_path(path: str) -> Option<str> from {}
struct std.mime.SniffOptions { scriptable: bool = false }
fn std.mime.sniff(bytes: [u8]) -> str from {}
fn std.mime.sniff_with(bytes: [u8], options: SniffOptions) -> str from {}
struct std.Overflow {}
struct std.NotFound {}
struct std.Malformed { at: u64 }
trait std.Eq
fn std.Eq.eq(a: Self, b: Self) -> bool
enum std.Ordering { Less, Equal, Greater }
trait std.Ord
fn std.Ord.cmp(a: Self, b: Self) -> Ordering
fn std.Ord.unordered(v: Self) -> bool
trait std.Hash
fn std.Hash.hash(v: Self) -> u64
trait std.Default
fn std.Default.default() -> Self from {}
struct std.DefaultAttrs { default: bool }
impl Hash for ()
impl Hash for bool
impl Hash for u8
impl Hash for u16
impl Hash for u32
impl Hash for u64
impl Hash for i8
impl Hash for i16
impl Hash for i32
impl Hash for i64
impl Hash for f32
impl Hash for f64
const std.hash.FNV_BASIS: u64 = 14695981039346656037
const std.hash.FNV_PRIME: u64 = 1099511628211
impl Hash for str
impl Eq for ()
impl Eq for bool
impl Eq for u8
impl Eq for u16
impl Eq for u32
impl Eq for u64
impl Eq for i8
impl Eq for i16
impl Eq for i32
impl Eq for i64
impl Eq for str
impl Eq for f32
impl Eq for f64
impl<T: std.Eq> std.Eq for [T]
impl Ord for u8
impl Ord for u16
impl Ord for u32
impl Ord for u64
impl Ord for i8
impl Ord for i16
impl Ord for i32
impl Ord for i64
impl Ord for f32
impl Ord for f64
impl Ord for str
impl Ord for ()
impl Ord for bool
impl Default for ()
impl Default for bool
impl Default for u8
impl Default for u16
impl Default for u32
impl Default for u64
impl Default for i8
impl Default for i16
impl Default for i32
impl Default for i64
impl Default for f32
impl Default for f64
impl Default for str
fn std.u8.wrapping_add(lhs: u8, rhs: u8) -> u8 = @intrinsic("wrapping_add")
fn std.u16.wrapping_add(lhs: u16, rhs: u16) -> u16 = @intrinsic("wrapping_add")
fn std.u32.wrapping_add(lhs: u32, rhs: u32) -> u32 = @intrinsic("wrapping_add")
fn std.u64.wrapping_add(lhs: u64, rhs: u64) -> u64 = @intrinsic("wrapping_add")
fn std.i8.wrapping_add(lhs: i8, rhs: i8) -> i8 = @intrinsic("wrapping_add")
fn std.i16.wrapping_add(lhs: i16, rhs: i16) -> i16 = @intrinsic("wrapping_add")
fn std.i32.wrapping_add(lhs: i32, rhs: i32) -> i32 = @intrinsic("wrapping_add")
fn std.i64.wrapping_add(lhs: i64, rhs: i64) -> i64 = @intrinsic("wrapping_add")
fn std.u8.wrapping_sub(lhs: u8, rhs: u8) -> u8 = @intrinsic("wrapping_sub")
fn std.u16.wrapping_sub(lhs: u16, rhs: u16) -> u16 = @intrinsic("wrapping_sub")
fn std.u32.wrapping_sub(lhs: u32, rhs: u32) -> u32 = @intrinsic("wrapping_sub")
fn std.u64.wrapping_sub(lhs: u64, rhs: u64) -> u64 = @intrinsic("wrapping_sub")
fn std.i8.wrapping_sub(lhs: i8, rhs: i8) -> i8 = @intrinsic("wrapping_sub")
fn std.i16.wrapping_sub(lhs: i16, rhs: i16) -> i16 = @intrinsic("wrapping_sub")
fn std.i32.wrapping_sub(lhs: i32, rhs: i32) -> i32 = @intrinsic("wrapping_sub")
fn std.i64.wrapping_sub(lhs: i64, rhs: i64) -> i64 = @intrinsic("wrapping_sub")
fn std.u8.wrapping_mul(lhs: u8, rhs: u8) -> u8 = @intrinsic("wrapping_mul")
fn std.u16.wrapping_mul(lhs: u16, rhs: u16) -> u16 = @intrinsic("wrapping_mul")
fn std.u32.wrapping_mul(lhs: u32, rhs: u32) -> u32 = @intrinsic("wrapping_mul")
fn std.u64.wrapping_mul(lhs: u64, rhs: u64) -> u64 = @intrinsic("wrapping_mul")
fn std.i8.wrapping_mul(lhs: i8, rhs: i8) -> i8 = @intrinsic("wrapping_mul")
fn std.i16.wrapping_mul(lhs: i16, rhs: i16) -> i16 = @intrinsic("wrapping_mul")
fn std.i32.wrapping_mul(lhs: i32, rhs: i32) -> i32 = @intrinsic("wrapping_mul")
fn std.i64.wrapping_mul(lhs: i64, rhs: i64) -> i64 = @intrinsic("wrapping_mul")
fn std.u8.wrapping_neg(x: u8) -> u8
fn std.u16.wrapping_neg(x: u16) -> u16
fn std.u32.wrapping_neg(x: u32) -> u32
fn std.u64.wrapping_neg(x: u64) -> u64
fn std.i8.wrapping_neg(x: i8) -> i8
fn std.i16.wrapping_neg(x: i16) -> i16
fn std.i32.wrapping_neg(x: i32) -> i32
fn std.i64.wrapping_neg(x: i64) -> i64
fn std.u8.carrying_add(lhs: u8, rhs: u8, carry: bool) -> (u8, bool) = @intrinsic("carrying_add")
fn std.u16.carrying_add(lhs: u16, rhs: u16, carry: bool) -> (u16, bool) = @intrinsic("carrying_add")
fn std.u32.carrying_add(lhs: u32, rhs: u32, carry: bool) -> (u32, bool) = @intrinsic("carrying_add")
fn std.u64.carrying_add(lhs: u64, rhs: u64, carry: bool) -> (u64, bool) = @intrinsic("carrying_add")
fn std.u8.borrowing_sub(lhs: u8, rhs: u8, borrow: bool) -> (u8, bool) = @intrinsic("borrowing_sub")
fn std.u16.borrowing_sub(lhs: u16, rhs: u16, borrow: bool) -> (u16, bool) = @intrinsic("borrowing_sub")
fn std.u32.borrowing_sub(lhs: u32, rhs: u32, borrow: bool) -> (u32, bool) = @intrinsic("borrowing_sub")
fn std.u64.borrowing_sub(lhs: u64, rhs: u64, borrow: bool) -> (u64, bool) = @intrinsic("borrowing_sub")
fn std.u8.checked_add(a: u8, b: u8) -> u8 fails { Overflow }
fn std.u8.checked_sub(a: u8, b: u8) -> u8 fails { Overflow }
fn std.u8.checked_mul(a: u8, b: u8) -> u8 fails { Overflow }
fn std.u16.checked_add(a: u16, b: u16) -> u16 fails { Overflow }
fn std.u16.checked_sub(a: u16, b: u16) -> u16 fails { Overflow }
fn std.u16.checked_mul(a: u16, b: u16) -> u16 fails { Overflow }
fn std.u32.checked_add(a: u32, b: u32) -> u32 fails { Overflow }
fn std.u32.checked_sub(a: u32, b: u32) -> u32 fails { Overflow }
fn std.u32.checked_mul(a: u32, b: u32) -> u32 fails { Overflow }
fn std.u64.checked_add(a: u64, b: u64) -> u64 fails { Overflow }
fn std.u64.checked_sub(a: u64, b: u64) -> u64 fails { Overflow }
fn std.u64.checked_mul(a: u64, b: u64) -> u64 fails { Overflow }
fn std.i8.checked_add(a: i8, b: i8) -> i8 fails { Overflow }
fn std.i8.checked_sub(a: i8, b: i8) -> i8 fails { Overflow }
fn std.i8.checked_mul(a: i8, b: i8) -> i8 fails { Overflow }
fn std.i16.checked_add(a: i16, b: i16) -> i16 fails { Overflow }
fn std.i16.checked_sub(a: i16, b: i16) -> i16 fails { Overflow }
fn std.i16.checked_mul(a: i16, b: i16) -> i16 fails { Overflow }
fn std.i32.checked_add(a: i32, b: i32) -> i32 fails { Overflow }
fn std.i32.checked_sub(a: i32, b: i32) -> i32 fails { Overflow }
fn std.i32.checked_mul(a: i32, b: i32) -> i32 fails { Overflow }
fn std.i64.checked_add(a: i64, b: i64) -> i64 fails { Overflow }
fn std.i64.checked_sub(a: i64, b: i64) -> i64 fails { Overflow }
fn std.i64.checked_mul(a: i64, b: i64) -> i64 fails { Overflow }
fn std.u8.saturating_add(lhs: u8, rhs: u8) -> u8
fn std.u8.saturating_mul(lhs: u8, rhs: u8) -> u8
fn std.u16.saturating_add(lhs: u16, rhs: u16) -> u16
fn std.u16.saturating_mul(lhs: u16, rhs: u16) -> u16
fn std.u32.saturating_add(lhs: u32, rhs: u32) -> u32
fn std.u32.saturating_mul(lhs: u32, rhs: u32) -> u32
fn std.u64.saturating_add(lhs: u64, rhs: u64) -> u64
fn std.u64.saturating_mul(lhs: u64, rhs: u64) -> u64
fn std.i8.saturating_add(lhs: i8, rhs: i8) -> i8
fn std.i8.saturating_mul(lhs: i8, rhs: i8) -> i8
fn std.i16.saturating_add(lhs: i16, rhs: i16) -> i16
fn std.i16.saturating_mul(lhs: i16, rhs: i16) -> i16
fn std.i32.saturating_add(lhs: i32, rhs: i32) -> i32
fn std.i32.saturating_mul(lhs: i32, rhs: i32) -> i32
fn std.i64.saturating_add(lhs: i64, rhs: i64) -> i64
fn std.i64.saturating_mul(lhs: i64, rhs: i64) -> i64
fn std.u64.saturating_sub(lhs: u64, rhs: u64) -> u64
fn std.u32.saturating_sub(lhs: u32, rhs: u32) -> u32
fn std.i32.saturating_sub(lhs: i32, rhs: i32) -> i32
fn std.i64.saturating_sub(lhs: i64, rhs: i64) -> i64
fn std.i32.unsigned_abs(x: i32) -> u32
fn std.i64.unsigned_abs(x: i64) -> u64
fn std.i64.div_floor(a: i64, b: i64) -> i64
fn std.i64.rem_floor(a: i64, b: i64) -> i64
const std.u8.MIN: u8 = 0
const std.u8.MAX: u8 = 255
const std.u16.MIN: u16 = 0
const std.u16.MAX: u16 = 65535
const std.u32.MIN: u32 = 0
const std.u32.MAX: u32 = 4294967295
const std.u32.MAX_U64: u64 = std.u64.MAX >> 32
const std.u64.MIN: u64 = 0
const std.u64.MAX: u64 = 18446744073709551615
const std.i8.MIN: i8 = -128
const std.i8.MAX: i8 = 127
const std.i16.MIN: i16 = -32768
const std.i16.MAX: i16 = 32767
const std.i32.MIN: i32 = -2147483648
const std.i32.MAX: i32 = 2147483647
const std.i64.MIN: i64 = -9223372036854775808
const std.i64.MAX: i64 = 9223372036854775807
type std.NonZeroU8 = u8 where self != 0
type std.NonZeroU16 = u16 where self != 0
type std.NonZeroU32 = u32 where self != 0
type std.NonZeroU64 = u64 where self != 0
type std.NonMaxU8 = u8 where self < std.u8.MAX
type std.NonMaxU16 = u16 where self < std.u16.MAX
type std.NonMaxU32 = u32 where self < std.u32.MAX
type std.NonMaxU64 = u64 where self < std.u64.MAX
fn std.NonZeroU8.new(v: u8) -> std.Option<std.NonZeroU8>
fn std.NonZeroU16.new(v: u16) -> std.Option<std.NonZeroU16>
fn std.NonZeroU32.new(v: u32) -> std.Option<std.NonZeroU32>
fn std.NonZeroU64.new(v: u64) -> std.Option<std.NonZeroU64>
fn std.NonMaxU8.new(v: u8) -> std.Option<std.NonMaxU8>
fn std.NonMaxU16.new(v: u16) -> std.Option<std.NonMaxU16>
fn std.NonMaxU32.new(v: u32) -> std.Option<std.NonMaxU32>
fn std.NonMaxU64.new(v: u64) -> std.Option<std.NonMaxU64>
struct std.DivByZero {}
fn std.u8.checked_div(a: u8, b: u8) -> u8 fails { std.DivByZero }
fn std.u8.checked_rem(a: u8, b: u8) -> u8 fails { std.DivByZero }
fn std.u8.checked_neg(a: u8) -> u8 fails { std.Overflow }
fn std.u16.checked_div(a: u16, b: u16) -> u16 fails { std.DivByZero }
fn std.u16.checked_rem(a: u16, b: u16) -> u16 fails { std.DivByZero }
fn std.u16.checked_neg(a: u16) -> u16 fails { std.Overflow }
fn std.u32.checked_div(a: u32, b: u32) -> u32 fails { std.DivByZero }
fn std.u32.checked_rem(a: u32, b: u32) -> u32 fails { std.DivByZero }
fn std.u32.checked_neg(a: u32) -> u32 fails { std.Overflow }
fn std.u64.checked_div(a: u64, b: u64) -> u64 fails { std.DivByZero }
fn std.u64.checked_rem(a: u64, b: u64) -> u64 fails { std.DivByZero }
fn std.u64.checked_neg(a: u64) -> u64 fails { std.Overflow }
fn std.i8.checked_div(a: i8, b: i8) -> i8 fails { std.DivByZero, std.Overflow }
fn std.i8.checked_rem(a: i8, b: i8) -> i8 fails { std.DivByZero, std.Overflow }
fn std.i8.checked_neg(a: i8) -> i8 fails { std.Overflow }
fn std.i16.checked_div(a: i16, b: i16) -> i16 fails { std.DivByZero, std.Overflow }
fn std.i16.checked_rem(a: i16, b: i16) -> i16 fails { std.DivByZero, std.Overflow }
fn std.i16.checked_neg(a: i16) -> i16 fails { std.Overflow }
fn std.i32.checked_div(a: i32, b: i32) -> i32 fails { std.DivByZero, std.Overflow }
fn std.i32.checked_rem(a: i32, b: i32) -> i32 fails { std.DivByZero, std.Overflow }
fn std.i32.checked_neg(a: i32) -> i32 fails { std.Overflow }
fn std.i64.checked_div(a: i64, b: i64) -> i64 fails { std.DivByZero, std.Overflow }
fn std.i64.checked_rem(a: i64, b: i64) -> i64 fails { std.DivByZero, std.Overflow }
fn std.i64.checked_neg(a: i64) -> i64 fails { std.Overflow }
fn std.u8.to_u16(x: u8) -> u16 = @intrinsic("cast")
fn std.u8.to_u32(x: u8) -> u32 = @intrinsic("cast")
fn std.u8.to_u64(x: u8) -> u64 = @intrinsic("cast")
fn std.u8.to_i8(x: u8) -> i8 = @intrinsic("cast")
fn std.u8.to_i16(x: u8) -> i16 = @intrinsic("cast")
fn std.u8.to_i32(x: u8) -> i32 = @intrinsic("cast")
fn std.u8.to_i64(x: u8) -> i64 = @intrinsic("cast")
fn std.u8.to_f32(x: u8) -> f32 = @intrinsic("cast")
fn std.u8.to_f64(x: u8) -> f64 = @intrinsic("cast")
fn std.u16.to_u8(x: u16) -> u8 = @intrinsic("cast")
fn std.u16.to_u32(x: u16) -> u32 = @intrinsic("cast")
fn std.u16.to_u64(x: u16) -> u64 = @intrinsic("cast")
fn std.u16.to_i8(x: u16) -> i8 = @intrinsic("cast")
fn std.u16.to_i16(x: u16) -> i16 = @intrinsic("cast")
fn std.u16.to_i32(x: u16) -> i32 = @intrinsic("cast")
fn std.u16.to_i64(x: u16) -> i64 = @intrinsic("cast")
fn std.u16.to_f32(x: u16) -> f32 = @intrinsic("cast")
fn std.u16.to_f64(x: u16) -> f64 = @intrinsic("cast")
fn std.u32.to_u8(x: u32) -> u8 = @intrinsic("cast")
fn std.u32.to_u16(x: u32) -> u16 = @intrinsic("cast")
fn std.u32.to_u64(x: u32) -> u64 = @intrinsic("cast")
fn std.u32.to_i8(x: u32) -> i8 = @intrinsic("cast")
fn std.u32.to_i16(x: u32) -> i16 = @intrinsic("cast")
fn std.u32.to_i32(x: u32) -> i32 = @intrinsic("cast")
fn std.u32.to_i64(x: u32) -> i64 = @intrinsic("cast")
fn std.u32.to_f32(x: u32) -> f32 = @intrinsic("cast")
fn std.u32.to_f64(x: u32) -> f64 = @intrinsic("cast")
fn std.u64.to_u8(x: u64) -> u8 = @intrinsic("cast")
fn std.u64.to_u16(x: u64) -> u16 = @intrinsic("cast")
fn std.u64.to_u32(x: u64) -> u32 = @intrinsic("cast")
fn std.u64.to_i8(x: u64) -> i8 = @intrinsic("cast")
fn std.u64.to_i16(x: u64) -> i16 = @intrinsic("cast")
fn std.u64.to_i32(x: u64) -> i32 = @intrinsic("cast")
fn std.u64.to_i64(x: u64) -> i64 = @intrinsic("cast")
fn std.u64.to_f32(x: u64) -> f32 = @intrinsic("cast")
fn std.u64.to_f64(x: u64) -> f64 = @intrinsic("cast")
fn std.i8.to_u8(x: i8) -> u8 = @intrinsic("cast")
fn std.i8.to_u16(x: i8) -> u16 = @intrinsic("cast")
fn std.i8.to_u32(x: i8) -> u32 = @intrinsic("cast")
fn std.i8.to_u64(x: i8) -> u64 = @intrinsic("cast")
fn std.i8.to_i16(x: i8) -> i16 = @intrinsic("cast")
fn std.i8.to_i32(x: i8) -> i32 = @intrinsic("cast")
fn std.i8.to_i64(x: i8) -> i64 = @intrinsic("cast")
fn std.i8.to_f32(x: i8) -> f32 = @intrinsic("cast")
fn std.i8.to_f64(x: i8) -> f64 = @intrinsic("cast")
fn std.i16.to_u8(x: i16) -> u8 = @intrinsic("cast")
fn std.i16.to_u16(x: i16) -> u16 = @intrinsic("cast")
fn std.i16.to_u32(x: i16) -> u32 = @intrinsic("cast")
fn std.i16.to_u64(x: i16) -> u64 = @intrinsic("cast")
fn std.i16.to_i8(x: i16) -> i8 = @intrinsic("cast")
fn std.i16.to_i32(x: i16) -> i32 = @intrinsic("cast")
fn std.i16.to_i64(x: i16) -> i64 = @intrinsic("cast")
fn std.i16.to_f32(x: i16) -> f32 = @intrinsic("cast")
fn std.i16.to_f64(x: i16) -> f64 = @intrinsic("cast")
fn std.i32.to_u8(x: i32) -> u8 = @intrinsic("cast")
fn std.i32.to_u16(x: i32) -> u16 = @intrinsic("cast")
fn std.i32.to_u32(x: i32) -> u32 = @intrinsic("cast")
fn std.i32.to_u64(x: i32) -> u64 = @intrinsic("cast")
fn std.i32.to_i8(x: i32) -> i8 = @intrinsic("cast")
fn std.i32.to_i16(x: i32) -> i16 = @intrinsic("cast")
fn std.i32.to_i64(x: i32) -> i64 = @intrinsic("cast")
fn std.i32.to_f32(x: i32) -> f32 = @intrinsic("cast")
fn std.i32.to_f64(x: i32) -> f64 = @intrinsic("cast")
fn std.i64.to_u8(x: i64) -> u8 = @intrinsic("cast")
fn std.i64.to_u16(x: i64) -> u16 = @intrinsic("cast")
fn std.i64.to_u32(x: i64) -> u32 = @intrinsic("cast")
fn std.i64.to_u64(x: i64) -> u64 = @intrinsic("cast")
fn std.i64.to_i8(x: i64) -> i8 = @intrinsic("cast")
fn std.i64.to_i16(x: i64) -> i16 = @intrinsic("cast")
fn std.i64.to_i32(x: i64) -> i32 = @intrinsic("cast")
fn std.i64.to_f32(x: i64) -> f32 = @intrinsic("cast")
fn std.i64.to_f64(x: i64) -> f64 = @intrinsic("cast")
fn std.f32.to_u8(x: f32) -> u8 = @intrinsic("cast")
fn std.f32.to_u16(x: f32) -> u16 = @intrinsic("cast")
fn std.f32.to_u32(x: f32) -> u32 = @intrinsic("cast")
fn std.f32.to_u64(x: f32) -> u64 = @intrinsic("cast")
fn std.f32.to_i8(x: f32) -> i8 = @intrinsic("cast")
fn std.f32.to_i16(x: f32) -> i16 = @intrinsic("cast")
fn std.f32.to_i32(x: f32) -> i32 = @intrinsic("cast")
fn std.f32.to_i64(x: f32) -> i64 = @intrinsic("cast")
fn std.f16.to_f32(x: f16) -> f32 = @intrinsic("cast")
fn std.f16.to_f64(x: f16) -> f64 = @intrinsic("cast")
fn std.f32.to_f16(x: f32) -> f16 = @intrinsic("cast")
fn std.f32.to_f64(x: f32) -> f64 = @intrinsic("cast")
fn std.f64.to_u8(x: f64) -> u8 = @intrinsic("cast")
fn std.f64.to_u16(x: f64) -> u16 = @intrinsic("cast")
fn std.f64.to_u32(x: f64) -> u32 = @intrinsic("cast")
fn std.f64.to_u64(x: f64) -> u64 = @intrinsic("cast")
fn std.f64.to_i8(x: f64) -> i8 = @intrinsic("cast")
fn std.f64.to_i16(x: f64) -> i16 = @intrinsic("cast")
fn std.f64.to_i32(x: f64) -> i32 = @intrinsic("cast")
fn std.f64.to_i64(x: f64) -> i64 = @intrinsic("cast")
fn std.f64.to_f16(x: f64) -> f16 = @intrinsic("cast")
fn std.f64.to_f32(x: f64) -> f32 = @intrinsic("cast")
fn std.u32.cast_signed(x: u32) -> i32
fn std.i32.cast_unsigned(x: i32) -> u32
fn std.u64.cast_signed(x: u64) -> i64
fn std.i64.cast_unsigned(x: i64) -> u64
fn std.f32.to_i32_sat(x: f32) -> i32
fn std.f32.to_u32_sat(x: f32) -> u32
fn std.f64.to_i32_sat(x: f64) -> i32
fn std.f64.to_u32_sat(x: f64) -> u32
fn std.f16.to_bits(x: f16) -> u16 = @intrinsic("bitcast")
fn std.f16.from_bits(x: u16) -> f16 = @intrinsic("bitcast")
fn std.f32.to_bits(x: f32) -> u32 = @intrinsic("bitcast")
fn std.f32.from_bits(x: u32) -> f32 = @intrinsic("bitcast")
fn std.f64.to_bits(x: f64) -> u64 = @intrinsic("bitcast")
fn std.f64.from_bits(x: u64) -> f64 = @intrinsic("bitcast")
const std.f16.SIGN: u16 = 0x8000
const std.f16.INF: u16 = 0x7c00
const std.f32.SIGN: u32 = 2_147_483_648
const std.f32.MANTISSA: u32 = 8_388_607
const std.f32.EXP: u32 = 8_388_608
const std.f32.INF: u32 = 0x7f80_0000
const std.f64.SIGN: u64 = 9_223_372_036_854_775_808
const std.f64.INF: u64 = 0x7ff0_0000_0000_0000
fn std.f32.sqrt(x: f32) -> f32 = @intrinsic("f32_sqrt")
fn std.f64.sqrt(x: f64) -> f64 = @intrinsic("f64_sqrt")
fn std.u64.isqrt(n: u64) -> u64
fn std.u32.isqrt(n: u32) -> u32
fn std.u16.isqrt(n: u16) -> u16
fn std.u8.isqrt(n: u8) -> u8
fn std.f32.abs(x: f32) -> f32 = @intrinsic("f32_abs")
fn std.f64.abs(x: f64) -> f64 = @intrinsic("f64_abs")
fn std.i8.abs(x: i8) -> i8
fn std.i16.abs(x: i16) -> i16
fn std.i32.abs(x: i32) -> i32
fn std.i64.abs(x: i64) -> i64
fn std.u8.black_box(x: u8) -> u8 = @intrinsic("black_box")
fn std.u16.black_box(x: u16) -> u16 = @intrinsic("black_box")
fn std.u32.black_box(x: u32) -> u32 = @intrinsic("black_box")
fn std.u64.black_box(x: u64) -> u64 = @intrinsic("black_box")
fn std.i8.black_box(x: i8) -> i8 = @intrinsic("black_box")
fn std.i16.black_box(x: i16) -> i16 = @intrinsic("black_box")
fn std.i32.black_box(x: i32) -> i32 = @intrinsic("black_box")
fn std.i64.black_box(x: i64) -> i64 = @intrinsic("black_box")
fn std.f16.black_box(x: f16) -> f16 = @intrinsic("black_box")
fn std.f32.black_box(x: f32) -> f32 = @intrinsic("black_box")
fn std.f64.black_box(x: f64) -> f64 = @intrinsic("black_box")
fn std.bool.black_box(x: bool) -> bool = @intrinsic("black_box")
enum std.Option<T> { None, Some { value: T } }
impl<T: std.Eq> std.Eq for Option<T>
fn std.Option.unwrap_or<T>(move o: Option<T>, move fallback: T) -> T
fn std.Option.unwrap_or_else<T: ?Discard>(move o: Option<T>, f: () -> T) -> T
fn std.Option.get<T: ?Discard>(move o: Option<T>) -> T fails { NotFound }
fn std.Option.is_some<T: ?Discard>(o: Option<T>) -> bool
fn std.Option.is_none<T: ?Discard>(o: Option<T>) -> bool
fn std.Option.take<T: std.Storable + ?Discard>(mut o: Option<T>) -> Option<T>
impl<T: ?Discard> std.Default for Option<T>
impl<T: std.Show + ?Discard> std.Show for Option<T>
fn std.Option.filter<T>(move o: Option<T>, keep: T -> bool fails E) -> Option<T> fails E
fn std.Option.map<T: ?Discard, U: ?Discard>(move o: Option<T>, f: (move T) -> U fails E) -> Option<U> fails E
fn std.Option.map_or<T: ?Discard, U>(move o: Option<T>, move default: U, f: (move T) -> U fails E) -> U fails E
fn std.Option.and_then<T: ?Discard, U: ?Discard>(move o: Option<T>, f: (move T) -> Option<U> fails E) -> Option<U> fails E
fn std.Option.ok_or<T: ?Discard, X>(move o: Option<T>, move error: X) -> Result<T, X>
fn std.Result.is_err<T: ?Discard, X: ?Discard>(r: Result<T, X>) -> bool
fn std.Ordering.then(o: Ordering, other: Ordering) -> Ordering
fn std.Ordering.then_with(o: Ordering, make: () -> Ordering fails E) -> Ordering fails E
fn std.Ordering.reverse(o: Ordering) -> Ordering
fn std.num.by_key<T, K: std.Ord>(a: T, b: T, key: T -> K) -> Ordering
impl std.Eq for Ordering
impl std.Hash for Ordering
impl std.Show for Ordering
fn std.os.linux() -> bool = @intrinsic("target_linux")
enum std.os.Os { Linux, MacOs, Windows, Wasm }
fn std.os.target() -> std.os.Os = @intrinsic("target_os_enum")
fn std.os.target_os() -> u8 = @intrinsic("target_os")
fn std.os.macos() -> bool
fn std.os.windows() -> bool
struct std.os.OsNames { exe_suffix: str, test_bin_suffix: str, dll_prefix: str, dll_suffix: str, null_device: str }
fn std.os.os_names(os: std.os.Os) -> std.os.OsNames
const std.os.EXE_SUFFIX: str = std.os.os_names(std.os.target()).exe_suffix
const std.os.TEST_BIN_SUFFIX: str = std.os.os_names(std.os.target()).test_bin_suffix
const std.os.DLL_PREFIX: str = std.os.os_names(std.os.target()).dll_prefix
const std.os.DLL_SUFFIX: str = std.os.os_names(std.os.target()).dll_suffix
const std.os.NULL_DEVICE: str = std.os.os_names(std.os.target()).null_device
struct std.os.Errno { code: i32 }
enum std.os.Attempt<T> { Done { value: T }, Again, Err { code: i32 } }
fn std.os.settle<T>(move got: std.os.Attempt<T>) -> Option<T> fails { std.os.Errno }
fn std.os.interrupted<T>(code: i32) -> std.os.Attempt<T>
linear struct std.os.Fd { .. }
struct std.os.SockAddrIn { len: u8, family: u8, port: u16, addr: u32, zero: [u8; 120] }
struct std.os.SockLen { len: u32 }
struct std.os.SockOpt { value: i32 }
struct std.os.SockValue { bytes: [u8; 128] }
fn std.os.SockValue.load_u32_le(value: std.os.SockValue, at: u64) -> u32 requires at <= 124u64
fn std.os.SockValue.load_u64_le(value: std.os.SockValue, at: u64) -> u64 requires at <= 120u64
fn std.os.SockValue.put_u32_le(mut value: std.os.SockValue, at: u64, x: u32) requires at <= 124u64
fn std.os.SockValue.put_u64_le(mut value: std.os.SockValue, at: u64, x: u64) requires at <= 120u64
struct std.os.PollFd { fd: i32, events: i16, revents: i16 }
struct std.os.PollBatch { items: [std.os.PollFd; 16] }
fn std.os.poll_batch(fd: i32, events: i16) -> std.os.PollBatch
struct std.os.Kevent64 { ident: u64, filter: i16, flags: u16, fflags: u32 = 0, data: i64 = 0, udata: u64, ext: [u64; 2] = [0; 2] }
shareable extern service std.os.Libc
fn std.os.Libc.open(path: str, flags: i32, ...mode: u32) -> i32 fails { std.os.Errno } = "open"
fn std.os.Libc.open_cstr(path: std.ffi.CStr, flags: i32, ...mode: u32) -> i32 fails { std.os.Errno } = "open"
fn std.os.Libc.fcntl(fd: i32, cmd: i32, ...arg: i32) -> i32 fails { std.os.Errno } = "fcntl"
fn std.os.Libc.fcntl_ptr(fd: i32, cmd: i32, ...arg: u64) -> i32 fails { std.os.Errno } = "fcntl"
fn std.os.Libc.read(fd: i32, mut buf: [u8]) -> i64 fails { std.os.Errno } = "read"
fn std.os.Libc.pread(fd: i32, mut buf: [u8], offset: i64) -> i64 fails { std.os.Errno } = "pread"
fn std.os.Libc.write(fd: i32, buf: [u8]) -> i64 fails { std.os.Errno } = "write"
fn std.os.Libc.writev(fd: i32, iov: [[u8]]) -> i64 fails { std.os.Errno } = "writev"
fn std.os.Libc.fstat(fd: i32, mut st: std.sys.CStat) -> i32 fails { std.os.Errno } = "fstat"
fn std.os.Libc.fsync(fd: i32) -> i32 fails { std.os.Errno } = "fsync"
fn std.os.Libc.flock(fd: i32, operation: i32) -> i32 fails { std.os.Errno } = "flock"
fn std.os.Libc.fdatasync(fd: i32) -> i32 fails { std.os.Errno } = "fdatasync"
fn std.os.Libc.unlink(path: str) -> i32 fails { std.os.Errno } = "unlink"
fn std.os.Libc.unlink_cstr(path: std.ffi.CStr) -> i32 fails { std.os.Errno } = "unlink"
fn std.os.Libc.rename(from: str, to: str) -> i32 fails { std.os.Errno } = "rename"
fn std.os.Libc.rename_cstr(from: std.ffi.CStr, to: std.ffi.CStr) -> i32 fails { std.os.Errno } = "rename"
fn std.os.Libc.socket(domain: i32, ty: i32, proto: i32) -> i32 fails { std.os.Errno } = "socket"
fn std.os.Libc.connect(fd: i32, addr: std.os.SockAddrIn, len: u32) -> i32 fails { std.os.Errno } = "connect"
fn std.os.Libc.setsockopt(fd: i32, level: i32, name: i32, value: std.os.SockOpt, len: u32) -> i32 fails { std.os.Errno } = "setsockopt"
fn std.os.Libc.getsockopt(fd: i32, level: i32, name: i32, mut value: std.os.SockValue, mut len: std.os.SockLen) -> i32 fails { std.os.Errno } = "getsockopt"
fn std.os.Libc.ioctl(fd: i32, request: u64, ...mut value: std.os.SockValue) -> i32 fails { std.os.Errno } = "ioctl"
fn std.os.Libc.poll(mut fds: std.os.PollBatch, nfds: std.ffi.CNfds, timeout_ms: i32) -> i32 fails { std.os.Errno } = "poll"
fn std.os.Libc.bind(fd: i32, addr: std.os.SockAddrIn, len: u32) -> i32 fails { std.os.Errno } = "bind"
fn std.os.Libc.listen(fd: i32, backlog: i32) -> i32 fails { std.os.Errno } = "listen"
fn std.os.Libc.accept(fd: i32, mut addr: std.os.SockAddrIn, mut len: std.os.SockLen) -> i32 fails { std.os.Errno } = "accept"
fn std.os.Libc.shutdown(fd: i32, how: i32) -> i32 fails { std.os.Errno } = "shutdown"
fn std.os.Libc.getsockname(fd: i32, mut addr: std.os.SockAddrIn, mut len: std.os.SockLen) -> i32 fails { std.os.Errno } = "getsockname"
fn std.os.Libc.getpeername(fd: i32, mut addr: std.os.SockAddrIn, mut len: std.os.SockLen) -> i32 fails { std.os.Errno } = "getpeername"
fn std.os.close(move fd: std.os.Fd) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.into_raw(move fd: std.os.Fd) -> i32
fn std.os.from_raw(raw: i32) -> std.os.Fd
fn std.os.print(s: str) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.eprint(s: str) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.filter(body: ([u8], mut std.bytes.Bytes) -> ()) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.exit(code: u8) needs { std.os.Libc }
shareable extern service std.os.Argv
fn std.os.Argv.get(index: u64) -> Option<str> = "blood_arg"
fn std.os.args() -> Vec<str> needs { std.sys.Env }
fn std.os.argv0_bytes() -> Option<std.bytes.Bytes> needs { std.sys.Env }
fn std.os.arg_bytes(index: u64) -> Option<std.bytes.Bytes> needs { std.sys.Env }
fn std.os.args_bytes() -> Vec<std.bytes.Bytes> needs { std.sys.Env }
fn std.os.env(name: str) -> str needs { std.sys.Env } fails { NotFound }
fn std.os.env_bytes(name: str) -> Option<std.bytes.Bytes> needs { std.sys.Env }
fn std.os.environ_bytes() -> Vec<std.bytes.Bytes> needs { std.sys.Env }
extern service std.os.ExitCleanup
fn std.os.ExitCleanup.register(out_fd: i32, bytes: [u8], input_fd: i32, exclusive: i32) -> i32 needs { std.os.ExitCleanup } fails { std.os.Errno }
fn std.os.ExitCleanup.step(on: [u8], off: [u8]) -> i32 needs { std.os.ExitCleanup }
fn std.os.ExitCleanup.finish() -> i32 needs { std.os.ExitCleanup }
fn std.os.ExitCleanup.clear() -> i32 needs { std.os.ExitCleanup }
fn std.os.cpu_count() -> u64 needs { std.os.Libc }
fn std.os.shell_quote(x: str) -> str
fn std.os.Errno.name(e: std.os.Errno) -> str
fn std.os.Errno.message(e: std.os.Errno) -> str
const std.os.EPERM: i32 = os_errno(0)
const std.os.ENOENT: i32 = os_errno(1)
const std.os.ESRCH: i32 = os_errno(2)
const std.os.EINTR: i32 = os_errno(3)
const std.os.EIO: i32 = os_errno(4)
const std.os.EBADF: i32 = os_errno(5)
const std.os.ECHILD: i32 = os_errno(6)
const std.os.EAGAIN: i32 = os_errno(7)
const std.os.ENOMEM: i32 = os_errno(8)
const std.os.EACCES: i32 = os_errno(9)
const std.os.EBUSY: i32 = os_errno(10)
const std.os.EEXIST: i32 = os_errno(11)
const std.os.EXDEV: i32 = os_errno(12)
const std.os.ENOTDIR: i32 = os_errno(13)
const std.os.EISDIR: i32 = os_errno(14)
const std.os.EINVAL: i32 = os_errno(15)
const std.os.ENFILE: i32 = os_errno(16)
const std.os.EMFILE: i32 = os_errno(17)
const std.os.ENOSPC: i32 = os_errno(18)
const std.os.ESPIPE: i32 = os_errno(19)
const std.os.EPIPE: i32 = os_errno(20)
const std.os.ENOTSUP: i32 = os_errno(21)
const std.os.EADDRINUSE: i32 = os_errno(22)
const std.os.ECONNABORTED: i32 = os_errno(23)
const std.os.ECONNRESET: i32 = os_errno(24)
const std.os.ENOBUFS: i32 = os_errno(25)
const std.os.EPROTO: i32 = os_errno(26)
const std.os.ETIMEDOUT: i32 = os_errno(27)
const std.os.ECONNREFUSED: i32 = os_errno(28)
const std.os.EINPROGRESS: i32 = os_errno(29)
const std.os.ELOOP: i32 = os_errno(30)
const std.os.ENAMETOOLONG: i32 = os_errno(31)
const std.os.ENOTEMPTY: i32 = os_errno(32)
const std.os.ENOSYS: i32 = os_errno(33)
const std.os.ENOTSOCK: i32 = os_errno(34)
const std.os.EMSGSIZE: i32 = os_errno(35)
const std.os.EPROTOTYPE: i32 = os_errno(36)
const std.os.ENOPROTOOPT: i32 = os_errno(37)
const std.os.EPROTONOSUPPORT: i32 = os_errno(38)
const std.os.EAFNOSUPPORT: i32 = os_errno(39)
const std.os.EADDRNOTAVAIL: i32 = os_errno(40)
const std.os.ENETUNREACH: i32 = os_errno(41)
const std.os.EISCONN: i32 = os_errno(42)
const std.os.ENOTCONN: i32 = os_errno(43)
const std.os.EHOSTUNREACH: i32 = os_errno(44)
const std.os.EALREADY: i32 = os_errno(45)
const std.os.EFBIG: i32 = os_errno(46)
const std.os.EROFS: i32 = os_errno(47)
const std.os.ERANGE: i32 = os_errno(48)
const std.os.ENOTTY: i32 = os_errno(49)
const std.os.ECANCELED: i32 = os_errno(50)
struct std.os.FileTimes { access: std.os.Timespec, modified: std.os.Timespec }
shareable extern service std.os.FdAtSys
fn std.os.FdAtSys.open(path: str, flags: i32, ...mode: u32) -> i32 fails { std.os.Errno } = "open"
fn std.os.FdAtSys.openat(dirfd: i32, name: std.ffi.CStr, flags: i32, ...mode: u32) -> i32 fails { std.os.Errno } = "openat"
fn std.os.FdAtSys.read(fd: i32, mut buf: [u8]) -> i64 fails { std.os.Errno } = "read"
fn std.os.FdAtSys.pread(fd: i32, mut buf: [u8], offset: i64) -> i64 fails { std.os.Errno } = "pread"
fn std.os.FdAtSys.write(fd: i32, buf: [u8]) -> i64 fails { std.os.Errno } = "write"
fn std.os.FdAtSys.pwrite(fd: i32, buf: [u8], offset: i64) -> i64 fails { std.os.Errno } = "pwrite"
fn std.os.FdAtSys.lseek(fd: i32, offset: i64, whence: i32) -> i64 fails { std.os.Errno } = "lseek"
fn std.os.FdAtSys.stat(path: str, mut st: std.sys.CStat) -> i32 fails { std.os.Errno } = "stat"
fn std.os.FdAtSys.fstat(fd: i32, mut st: std.sys.CStat) -> i32 fails { std.os.Errno } = "fstat"
fn std.os.FdAtSys.fstatat(dirfd: i32, name: std.ffi.CStr, mut st: std.sys.CStat, flags: i32) -> i32 fails { std.os.Errno } = "fstatat"
fn std.os.FdAtSys.getdirentries(fd: i32, mut buf: [u8], mut base: std.sys.DirSeek) -> i64 fails { std.os.Errno } = "__getdirentries64"
const std.os.AT_FDCWD: i32 = if std.os.linux() { -100 } else { -2 }
const std.os.AT_REMOVEDIR: i32 = if std.os.linux() { 512 } else { 128 }
const std.os.AT_SYMLINK_NOFOLLOW: i32 = if std.os.linux() { 256 } else { 32 }
const std.os.UTIME_NOW: i64 = if std.os.linux() { 1073741823i64 } else { -1i64 }
const std.os.UTIME_OMIT: i64 = if std.os.linux() { 1073741822i64 } else { -2i64 }
const std.os.AT_EACCESS: i32 = if std.os.linux() { 512 } else { 16 }
const std.os.X_OK: i32 = 1
const std.os.AT_REALDEV: i32 = if std.os.linux() { 0 } else { 512 }
const std.os.AT_EMPTY_PATH: i32 = if std.os.linux() { 4096 } else { 0 }
const std.os.AT_STATX_DONT_SYNC: i32 = if std.os.linux() { 16384 } else { 0 }
const std.os.SEEK_SET: i32 = 0
const std.os.SEEK_CUR: i32 = 1
const std.os.SEEK_END: i32 = 2
fn std.os.getdents64(fd: i32, mut buf: [u8]) -> i64 needs { std.os.FdAtSys } fails { std.os.Errno }
fn std.os.write_stderr(bytes: [u8]) needs { std.os.Libc }
struct std.os.BorrowedFd { .. }
fn std.os.Fd.borrow(f: view std.os.Fd) -> std.os.BorrowedFd from { f }
fn std.os.borrow_fd_opt(opt: std.Option<std.os.Fd>) -> std.Option<std.os.BorrowedFd> from { opt }
fn std.os.BorrowedFd.raw_fd(fd: std.os.BorrowedFd) -> i32
fn std.os.BorrowedFd.read(fd: std.os.BorrowedFd, mut buf: [u8]) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedFd.pread(fd: std.os.BorrowedFd, mut buf: [u8], offset: u64) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedFd.pwrite(fd: std.os.BorrowedFd, buf: [u8], offset: u64) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedFd.fstat(fd: std.os.BorrowedFd) -> std.sys.CStat needs { std.os.Libc } fails { std.os.Errno }
fn std.os.mmap_ro_fd(fd: std.os.BorrowedFd, len: u64) -> std.ReadMap needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedFd.mmap_ro_fd(fd: std.os.BorrowedFd, len: u64) -> std.ReadMap needs { std.os.Libc } fails { std.os.Errno }
fn std.os.mmap_ro_fd_at(fd: std.os.BorrowedFd, offset: u64, len: u64) -> std.ReadMap needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedFd.mmap_ro_fd_at(fd: std.os.BorrowedFd, offset: u64, len: u64) -> std.ReadMap needs { std.os.Libc } fails { std.os.Errno }
fn std.os.Fd.read(fd: std.os.Fd, mut buf: [u8]) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.Fd.pread(fd: std.os.Fd, mut buf: [u8], offset: u64) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedFd.pwrite_non_append(fd: std.os.BorrowedFd, buf: [u8], offset: u64) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.Fd.pwrite(fd: std.os.Fd, buf: [u8], offset: u64) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.Fd.pwrite_non_append(fd: std.os.Fd, buf: [u8], offset: u64) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.Fd.fstat(fd: std.os.Fd) -> std.sys.CStat needs { std.os.Libc } fails { std.os.Errno }
fn std.os.Fd.lseek(fd: std.os.Fd, offset: i64, whence: i32) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.openat(dirfd: std.os.Fd, name: str, flags: i32, mode: u32) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.ftruncate(mut fd: std.os.Fd, len: u64) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.o_nofollow_for(is_linux: bool, arch: std.os.CpuArch) -> i32
fn std.os.o_nofollow() -> i32
fn std.os.o_directory_for(is_linux: bool, arch: std.os.CpuArch) -> i32
fn std.os.o_directory() -> i32
linear struct std.os.DirFd { .. }
struct std.os.BorrowedDirFd { .. }
fn std.os.DirFd.borrow_dir(d: view std.os.DirFd) -> std.os.BorrowedDirFd from { d }
fn std.os.BorrowedDirFd.as_fd(dir: std.os.BorrowedDirFd) -> std.os.BorrowedFd from { dir }
fn std.os.BorrowedDirFd.raw_fd(dir: std.os.BorrowedDirFd) -> i32
fn std.os.DirFd.open_dir(path: str) -> std.os.DirFd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.open_dir_at(dir: std.os.BorrowedDirFd, rel: str) -> std.os.DirFd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.open_dir_at(dir: std.os.DirFd, rel: str) -> std.os.DirFd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.open_file_at(dir: std.os.BorrowedDirFd, rel: str) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.open_file_at(dir: std.os.DirFd, rel: str) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.sync(dir: std.os.BorrowedDirFd) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.sync(dir: std.os.DirFd) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.borrow(d: view std.os.DirFd) -> std.os.BorrowedFd from { d }
fn std.os.DirFd.raw_fd(dir: std.os.DirFd) -> i32
fn std.os.DirFd.into_raw(move dir: std.os.DirFd) -> i32
fn std.os.DirFd.from_raw(raw: i32) -> std.os.DirFd needs { std.os.Libc }
fn std.os.DirFd.close(move dir: std.os.DirFd) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.close_quiet(move dir: std.os.DirFd) needs { std.os.Libc }
fn std.os.DirFd.open_dir_nofollow(path: str) -> std.os.DirFd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.open_dir_at_nofollow(dir: std.os.BorrowedDirFd, rel: str) -> std.os.DirFd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.open_dir_at_nofollow(dir: std.os.DirFd, rel: str) -> std.os.DirFd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.open_dir_at_in(dir: std.os.BorrowedDirFd, buf: std.bytes.Bytes, off: u64, len: u64) -> std.os.DirFd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.open_dir_at_in(dir: std.os.DirFd, buf: std.bytes.Bytes, off: u64, len: u64) -> std.os.DirFd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.open_dir_at_nofollow_in(dir: std.os.BorrowedDirFd, buf: std.bytes.Bytes, off: u64, len: u64) -> std.os.DirFd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.open_dir_at_nofollow_in(dir: std.os.DirFd, buf: std.bytes.Bytes, off: u64, len: u64) -> std.os.DirFd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.open_dir_bytes(path: [u8]) -> std.os.DirFd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.open_dir_nofollow_bytes(path: [u8]) -> std.os.DirFd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.open_dir_at_bytes(dir: std.os.BorrowedDirFd, rel: [u8]) -> std.os.DirFd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.open_dir_at_bytes(dir: std.os.DirFd, rel: [u8]) -> std.os.DirFd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.open_dir_at_nofollow_bytes(dir: std.os.BorrowedDirFd, rel: [u8]) -> std.os.DirFd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.open_dir_at_nofollow_bytes(dir: std.os.DirFd, rel: [u8]) -> std.os.DirFd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.open_path_bytes(path: [u8], follow_final: bool) -> std.os.DirFd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.open_at_bytes(dir: std.os.BorrowedDirFd, rel: [u8], flags: i32, mode: u32) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.open_at_bytes(dir: std.os.DirFd, rel: [u8], flags: i32, mode: u32) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.open_file_at_in(dir: std.os.BorrowedDirFd, buf: std.bytes.Bytes, off: u64, len: u64) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.open_file_at_in(dir: std.os.DirFd, buf: std.bytes.Bytes, off: u64, len: u64) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.mkdir_at_bytes(dir: std.os.BorrowedDirFd, rel: [u8], mode: u32) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.mkdir_at_bytes(dir: std.os.DirFd, rel: [u8], mode: u32) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.link_at_bytes(old_dir: std.os.BorrowedDirFd, old_rel: [u8], new_dir: std.os.BorrowedDirFd, new_rel: [u8], flags: i32) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.link_at_bytes(old_dir: std.os.DirFd, old_rel: [u8], new_dir: std.os.DirFd, new_rel: [u8], flags: i32) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.rename_at_bytes(old_dir: std.os.BorrowedDirFd, old_rel: [u8], new_dir: std.os.BorrowedDirFd, new_rel: [u8]) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.rename_at_bytes(old_dir: std.os.DirFd, old_rel: [u8], new_dir: std.os.DirFd, new_rel: [u8]) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.fstatat_in(dir: std.os.BorrowedDirFd, buf: std.bytes.Bytes, off: u64, len: u64, mut st: std.sys.CStat, flags: i32,) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.fstatat_in(dir: std.os.DirFd, buf: std.bytes.Bytes, off: u64, len: u64, mut st: std.sys.CStat, flags: i32,) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.fstatat_bytes(dir: std.os.BorrowedDirFd, rel: [u8], flags: i32) -> std.sys.CStat needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.fstatat_bytes(dir: std.os.DirFd, rel: [u8], flags: i32) -> std.sys.CStat needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.access_bytes(dir: std.os.BorrowedDirFd, rel: [u8], mode: i32) -> bool needs { std.os.Libc }
fn std.os.DirFd.access_bytes(dir: std.os.DirFd, rel: [u8], mode: i32) -> bool needs { std.os.Libc }
fn std.os.BorrowedDirFd.statx_in(dir: std.os.BorrowedDirFd, buf: std.bytes.Bytes, off: u64, len: u64, flags: i32, mask: u32, mut stx: std.os.StatxBuf,) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.statx_in(dir: std.os.DirFd, buf: std.bytes.Bytes, off: u64, len: u64, flags: i32, mask: u32, mut stx: std.os.StatxBuf,) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.statx_self(dir: std.os.BorrowedDirFd, mask: u32, mut stx: std.os.StatxBuf) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.statx_self(dir: std.os.DirFd, mask: u32, mut stx: std.os.StatxBuf) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.unlink_at(dir: std.os.BorrowedDirFd, rel: str, flags: i32) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.unlink_at(dir: std.os.DirFd, rel: str, flags: i32) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.unlink_at_in(dir: std.os.BorrowedDirFd, buf: std.bytes.Bytes, off: u64, len: u64, flags: i32) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.unlink_at_in(dir: std.os.DirFd, buf: std.bytes.Bytes, off: u64, len: u64, flags: i32) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.unlink_at_bytes(dir: std.os.BorrowedDirFd, rel: [u8], flags: i32) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.unlink_at_bytes(dir: std.os.DirFd, rel: [u8], flags: i32) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.linux_fs_magic(dir: std.os.BorrowedDirFd) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.linux_fs_magic(dir: std.os.DirFd) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.is_linux_kernfs(dir: std.os.BorrowedDirFd) -> bool needs { std.os.Libc }
fn std.os.DirFd.is_linux_kernfs(dir: std.os.DirFd) -> bool needs { std.os.Libc }
fn std.os.BorrowedDirFd.fstatat(dir: std.os.BorrowedDirFd, rel: str, flags: i32) -> std.sys.CStat needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.fstatat(dir: std.os.DirFd, rel: str, flags: i32) -> std.sys.CStat needs { std.os.Libc } fails { std.os.Errno }
struct std.os.RawDirent { name_off: u64, name_len: u64, dtype: u8, hidden: bool = false, ino: u64 = 0u64 }
struct std.os.DirCursor { .. }
fn std.os.DirCursor.new() -> std.os.DirCursor
fn std.os.DirCursor.chunk_bytes(cur: std.os.DirCursor) -> u64
fn std.os.DirCursor.over(filled: u64, at: u64) -> std.os.DirCursor
fn std.os.DirCursor.at(cur: std.os.DirCursor) -> u64
fn std.os.DirCursor.read_chunk(mut cur: std.os.DirCursor, dir: std.os.DirFd, mut buf: std.bytes.Bytes, chunk_cap: u64,) -> bool needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirCursor.chunk_has_name(cur: std.os.DirCursor, buf: std.bytes.Bytes, target: str) -> bool
fn std.os.DirCursor.next_in_chunk(mut cur: std.os.DirCursor, buf: std.bytes.Bytes,) -> std.Option<std.os.RawDirent> fails { std.os.Errno }
fn std.os.DirCursor.next(mut cur: std.os.DirCursor, dir: std.os.DirFd, mut buf: std.bytes.Bytes, chunk_cap: u64,) -> std.Option<std.os.RawDirent> needs { std.os.Libc } fails { std.os.Errno }
fn std.os.validate_single_leaf_bytes_in(is_windows: bool, leaf: [u8]) fails { std.os.Errno }
fn std.os.BorrowedDirFd.remove_tree_at_bytes(parent: std.os.BorrowedDirFd, leaf: [u8]) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.remove_tree_at_bytes(parent: std.os.DirFd, leaf: [u8]) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.list_dir_into(dir: std.os.BorrowedDirFd, mut out: std.Vec<std.sys.DirEntry>) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.list_dir_into(dir: std.os.DirFd, mut out: std.Vec<std.sys.DirEntry>) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.list_dir(dir: std.os.BorrowedDirFd) -> std.Vec<std.sys.DirEntry> needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.list_dir(dir: std.os.DirFd) -> std.Vec<std.sys.DirEntry> needs { std.os.Libc } fails { std.os.Errno }
fn std.os.nofile_soft_limit() -> u64 needs { std.os.Libc }
fn std.os.nproc_soft_limit() -> u64 needs { std.os.Libc }
fn std.os.raise_stack_limit(want: u64) -> u64 needs { std.os.Libc }
fn std.os.open_bytes(path: [u8], flags: i32, mode: u32) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.stat_bytes(path: [u8]) -> std.sys.CStat needs { std.os.Libc } fails { std.os.Errno }
fn std.os.lstat_bytes_code(path: [u8], mut st: std.sys.CStat) -> i32 needs { std.os.Libc }
fn std.os.lstat_bytes(path: [u8]) -> std.sys.CStat needs { std.os.Libc } fails { std.os.Errno }
fn std.os.unlink_bytes(path: [u8]) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.unlink_bytes_quiet(path: [u8]) needs { std.os.Libc }
fn std.os.rmdir_bytes(path: [u8]) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.mkdir_bytes(path: [u8], mode: u32) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.link_bytes(from: [u8], to: [u8]) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.rename_bytes(from: [u8], to: [u8]) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.readlinkat(dir: std.os.BorrowedDirFd, name: str, mut buf: [u8]) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.readlinkat(dir: std.os.DirFd, name: str, mut buf: [u8]) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.symlinkat(dir: std.os.BorrowedDirFd, target: str, name: str) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.symlinkat(target: str, dir: std.os.DirFd, name: str) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.symlink(target: str, link: str) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.futimens(raw_fd: i32, times: std.os.FileTimes) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.BorrowedDirFd.utimensat(dir: std.os.BorrowedDirFd, name: str, times: std.os.FileTimes, flags: i32) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.utimensat(dir: std.os.DirFd, name: str, times: std.os.FileTimes, flags: i32) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.utimens(path: str, times: std.os.FileTimes, flags: i32) needs { std.os.Libc } fails { std.os.Errno }
struct std.os.DirPin { .. }
linear struct std.os.DirPinPool { .. }
fn std.os.DirPinPool.new(budget: u32) -> std.os.DirPinPool
fn std.os.DirPinPool.pinned_count(pool: std.os.DirPinPool) -> u32
fn std.os.DirPinPool.pin_or_close(pool: std.os.DirPinPool, move dir: std.os.DirFd, refs: u32,) -> std.Option<std.os.DirPin> needs { std.os.Libc }
fn std.os.DirPinPool.open_dir_at_nofollow_in(pool: std.os.DirPinPool, pin: std.os.DirPin, buf: std.bytes.Bytes, off: u64, len: u64,) -> std.os.DirFd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirPinPool.fstatat_in(pool: std.os.DirPinPool, pin: std.os.DirPin, buf: std.bytes.Bytes, off: u64, len: u64, mut st: std.sys.CStat, flags: i32,) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirPinPool.statx_in(pool: std.os.DirPinPool, pin: std.os.DirPin, buf: std.bytes.Bytes, off: u64, len: u64, flags: i32, mask: u32, mut stx: std.os.StatxBuf,) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirPinPool.release(pool: std.os.DirPinPool, pin: std.os.DirPin) needs { std.os.Libc }
fn std.os.DirPinPool.close(move pool: std.os.DirPinPool) needs { std.os.Libc }
struct std.os.StatxBuf { mask: u32, blksize: u32, attributes: u64, nlink: u32, uid: u32, gid: u32, mode: u16, pad0: u16, ino: u64, size: u64, blocks: u64, attributes_mask: u64, atime_sec: i64, atime_nsec: u32, atime_pad: i32, btime_sec: i64, btime_nsec: u32, btime_pad: i32, ctime_sec: i64, ctime_nsec: u32, ctime_pad: i32, mtime_sec: i64, mtime_nsec: u32, mtime_pad: i32, rdev_major: u32, rdev_minor: u32, dev_major: u32, dev_minor: u32, spare: [u64; 14] }
fn std.os.zero_statx() -> std.os.StatxBuf
fn std.os.linux_makedev(major: u32, minor: u32) -> u64
fn std.os.StatxBuf.dev(stx: std.os.StatxBuf) -> u64
const std.os.STATX_TYPE: u32 = 1u32
const std.os.STATX_NLINK: u32 = 4u32
const std.os.STATX_MTIME: u32 = 64u32
const std.os.STATX_INO: u32 = 256u32
const std.os.STATX_SIZE: u32 = 512u32
const std.os.STATX_BLOCKS: u32 = 1024u32
const std.os.STATX_BTIME: u32 = 2048u32
const std.os.STATX_LITE: u32 = std.os.STATX_TYPE | std.os.STATX_NLINK | std.os.STATX_INO | std.os.STATX_SIZE | std.os.STATX_BLOCKS
const std.os.STATX_LITE_MTIME: u32 = std.os.STATX_LITE | std.os.STATX_MTIME
fn std.os.is_linux_kernfs_magic(magic: u64) -> bool
const std.os.KTLS_SET_RECORD_TYPE: i32 = 1i32
const std.os.KTLS_GET_RECORD_TYPE: i32 = 2i32
const std.os.TLS_RECORD_CHANGE_CIPHER_SPEC: u8 = 20u8
const std.os.TLS_RECORD_ALERT: u8 = 21u8
const std.os.TLS_RECORD_HANDSHAKE: u8 = 22u8
const std.os.TLS_RECORD_APPLICATION_DATA: u8 = 23u8
struct std.os.KtlsRecv { bytes: u64, record_type: Option<u8>, cmsg_truncated: bool }
const std.os.KTLS_EKEYEXPIRED_LINUX: i32 = 127i32
const std.os.KTLS_IV_LEN: u64 = 12u64
const std.os.KTLS_MAX_INFO_BYTES: u64 = 56u64
enum std.os.KtlsCipher { Aes128Gcm, Aes256Gcm, ChaCha20Poly1305 }
fn std.os.KtlsCipher.key_len(c: std.os.KtlsCipher) -> u64
enum std.os.KtlsDir { Tx, Rx }
enum std.os.KtlsOutcome { Enabled, Unsupported, Denied, AlreadyAttached, InvalidInput, Err { code: i32 } }
fn std.os.ktls_pack_tls13(cipher: std.os.KtlsCipher, key: [u8], iv: [u8], seq: u64, mut out: [u8],) -> Option<u32>
fn std.os.ktls_attach_ulp(fd: std.os.BorrowedFd) -> std.os.KtlsOutcome needs { std.os.Libc }
fn std.os.ktls_configure(fd: std.os.BorrowedFd, dir: std.os.KtlsDir, cipher: std.os.KtlsCipher, key: [u8], iv: [u8], seq: u64,) -> std.os.KtlsOutcome needs { std.os.Libc }
fn std.os.ktls_enable(fd: std.os.BorrowedFd, dir: std.os.KtlsDir, cipher: std.os.KtlsCipher, key: [u8], iv: [u8], seq: u64,) -> std.os.KtlsOutcome needs { std.os.Libc }
fn std.os.ktls_parse_record_type_cmsg(buf: [u8], controllen: u64) -> Option<u8>
fn std.os.ktls_recv(fd: std.os.BorrowedFd, mut buf: [u8], flags: i32,) -> std.os.KtlsRecv needs { std.os.Libc } fails { std.os.Errno }
fn std.os.ktls_send_record(fd: std.os.BorrowedFd, record_type: u8, bytes: [u8], flags: i32,) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.sockaddr_in_for(os: u8, port: u16, addr: u32) -> std.os.SockAddrIn
fn std.os.sockaddr_in(port: u16, addr: u32) -> std.os.SockAddrIn
fn std.os.sockaddr_in6_for(os: u8, port: u16, addr: [u8; 16], scope_id: u32) -> std.os.SockAddrIn
fn std.os.sockaddr_in6(port: u16, addr: [u8; 16], scope_id: u32) -> std.os.SockAddrIn
fn std.os.sockaddr_in6_decode_for(os: u8, peer: std.os.SockAddrIn, peer_len: u32,) -> std.sys.SocketAddr fails { std.os.Errno }
fn std.os.sockaddr_decode_for(os: u8, peer: std.os.SockAddrIn, peer_len: u32,) -> std.sys.SocketAddr fails { std.os.Errno }
fn std.os.sockaddr_decode(peer: std.os.SockAddrIn, peer_len: u32,) -> std.sys.SocketAddr fails { std.os.Errno }
fn std.os.sockaddr_encode(addr: std.sys.SocketAddr) -> (std.os.SockAddrIn, u32)
fn std.os.htons(x: u16) -> u16
fn std.os.htonl(x: u32) -> u32
const std.os.AF_UNSPEC: i32 = 0
const std.os.AF_INET: i32 = 2
const std.os.AF_INET6: i32 = net_consts_for_os(std.os.target()).af_inet6
const std.os.SOCK_STREAM: i32 = 1
const std.os.SOCK_DGRAM: i32 = 2
const std.os.SOCK_CLOEXEC: i32 = if std.os.linux() { 524288 } else { 0 }
const std.os.SOCK_NONBLOCK: i32 = if std.os.linux() { 2048 } else { 0 }
const std.os.SOL_SOCKET: i32 = net_consts_for_os(std.os.target()).sol_socket
const std.os.SO_REUSEADDR: i32 = net_consts_for_os(std.os.target()).so_reuseaddr
const std.os.SO_BROADCAST: i32 = net_consts_for_os(std.os.target()).so_broadcast
const std.os.SO_EXCLUSIVEADDRUSE: i32 = -5
const std.os.SO_REUSEPORT: i32 = match std.os.target() { .Linux => 15, .MacOs => 512, .Windows | .Wasm => 0 }
const std.os.SO_ERROR: i32 = net_consts_for_os(std.os.target()).so_error
const std.os.SO_NOSIGPIPE: i32 = 4130
const std.os.SO_MARK: i32 = if std.os.linux() { 36 } else { 0 }
const std.os.MSG_NOSIGNAL: i32 = if std.os.linux() { 16384 } else { 0 }
const std.os.MSG_MORE: i32 = if std.os.linux() { 32768 } else { 0 }
const std.os.SHUT_WR: i32 = 1
const std.os.SO_NWRITE: i32 = 4132
const std.os.SIGPIPE: i32 = 13
const std.os.IPPROTO_TCP: i32 = 6
const std.os.IPPROTO_IPV6: i32 = 41
const std.os.IPV6_V6ONLY: i32 = match std.os.target() { .Linux => 26i32, .MacOs | .Windows => 27i32, .Wasm => 0i32 }
const std.os.IPPROTO_UDP: i32 = 17
const std.os.TCP_NODELAY: i32 = 1
const std.os.TCP_CORK: i32 = if std.os.linux() { 3 } else { 0 }
const std.os.TCP_NOPUSH: i32 = if std.os.target() is .MacOs { 4 } else { 0 }
const std.os.TCP_DEFER_ACCEPT: i32 = if std.os.linux() { 9 } else { 0 }
const std.os.TCP_QUICKACK: i32 = if std.os.linux() { 12 } else { 0 }
const std.os.TCP_FASTOPEN: i32 = match std.os.target() { .Linux => 23, .MacOs => 261, .Windows | .Wasm => 15 }
const std.os.UDP_SEGMENT: i32 = if std.os.linux() { 103 } else { 0 }
const std.os.UDP_GRO: i32 = if std.os.linux() { 104 } else { 0 }
const std.os.SO_SNDBUF: i32 = net_consts_for_os(std.os.target()).so_sndbuf
const std.os.SO_RCVBUF: i32 = net_consts_for_os(std.os.target()).so_rcvbuf
const std.os.TCP_NOTSENT_LOWAT: i32 = if std.os.linux() { 25 } else { 513 }
const std.os.TCP_INFO: i32 = 11
const std.os.TCP_CONNECTION_INFO: i32 = 262
const std.os.TIOCOUTQ: u64 = if std.os.linux() { 0x5411 } else { 0x40047473 }
const std.os.FIONREAD: u64 = net_consts_for_os(std.os.target()).fionread
const std.os.FIONBIO: u64 = 0x8004667e
const std.os.POLLIN: i16 = 1
const std.os.POLLOUT: i16 = 4
const std.os.POLLERR: i16 = 8
const std.os.POLLHUP: i16 = 16
fn std.os.socket_stream() -> i32 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.socket_of(ty: i32) -> i32 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.socket_of_v6(ty: i32) -> i32 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.tcp_listen_with(addr: std.sys.SocketAddr, options: std.sys.ListenOptions,) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.tcp_listen(addr: u32, port: u16, backlog: i32) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.tcp_listen_reuseport(addr: u32, port: u16, backlog: i32) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.stream_options(fd: std.os.Fd) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.accept(listener: std.os.Fd) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.accept_nonblocking(listener: std.os.Fd) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.send(fd: std.os.Fd, bytes: [u8]) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.send_more(fd: std.os.Fd, bytes: [u8]) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.recv(fd: std.os.Fd, mut buf: [u8]) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.send_all(fd: std.os.Fd, bytes: [u8]) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.send_vectored2(fd: std.os.BorrowedFd, a: [u8], b: [u8]) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.sendfile(sock: std.os.BorrowedFd, file: std.os.BorrowedFd, offset: u64, len: u64,) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.bind(fd: std.os.Fd, addr: std.sys.SocketAddr) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.send_to(fd: std.os.Fd, addr: std.sys.SocketAddr, bytes: [u8]) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.recv_from_into(fd: std.os.Fd, mut into: std.bytes.Bytes, max: u64) -> std.sys.DatagramInfo needs { std.os.Libc } fails { std.os.Errno }
fn std.os.recv_from_slice(fd: std.os.Fd, mut buf: [u8]) -> std.sys.DatagramInfo needs { std.os.Libc } fails { std.os.Errno }
fn std.os.shutdown_write(fd: std.os.Fd) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.port_of(fd: std.os.Fd) -> u16 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.peer_addr(fd: std.os.Fd) -> u32 needs { std.os.Libc } fails { std.os.Errno }
enum std.os.TcpConnectStart { Connected { fd: std.os.Fd }, InProgress { fd: std.os.Fd } }
fn std.os.tcp_connect_start(addr: std.sys.SocketAddr) -> std.os.TcpConnectStart needs { std.os.Libc } fails { std.os.Errno }
fn std.os.tcp_connect_finish(fd: std.os.Fd) -> () needs { std.os.Libc } fails { std.os.Errno }
fn std.os.tcp_connect(addr: u32, port: u16, timeout: Option<std.os.Timespec>) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.tcp_connect_addr(addr: std.sys.SocketAddr, timeout: Option<std.os.Timespec>,) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.connect_fd(fd: std.os.Fd, addr: std.sys.SocketAddr,) -> () needs { std.os.Libc } fails { std.os.Errno }
fn std.os.timeout_ms(timeout: Option<std.os.Timespec>) -> i32
fn std.os.remaining_ms(deadline: u64, now: u64) -> i32
fn std.os.set_option(fd: std.os.Fd, level: i32, name: i32, value: i32) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.get_option(fd: std.os.Fd, level: i32, name: i32) -> i32 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.fcntl_nonblocking(raw: i32, nonblocking: bool) -> () needs { std.os.Libc } fails { std.os.Errno }
fn std.os.set_nonblocking(fd: std.os.Fd) -> () needs { std.os.Libc } fails { std.os.Errno }
fn std.os.bytes_readable(fd: std.os.Fd) -> u64 needs { std.os.Libc } fails { std.os.Errno }
const std.os.EVFILT_READ: i16 = -1
const std.os.EVFILT_WRITE: i16 = -2
const std.os.EVFILT_SIGNAL: i16 = -6
const std.os.EVFILT_TIMER: i16 = -7
const std.os.EVFILT_USER: i16 = -10
const std.os.EV_ADD: u16 = 1
const std.os.EV_DELETE: u16 = 2
const std.os.EV_ENABLE: u16 = 4
const std.os.EV_DISABLE: u16 = 8
const std.os.EV_ONESHOT: u16 = 16
const std.os.EV_CLEAR: u16 = 32
const std.os.EV_ERROR: u16 = 16384
const std.os.EV_EOF: u16 = 32768
const std.os.NOTE_SECONDS: u32 = 1
const std.os.NOTE_USECONDS: u32 = 2
const std.os.NOTE_NSECONDS: u32 = 4
const std.os.NOTE_ABSOLUTE: u32 = 8
const std.os.NOTE_LEEWAY: u32 = 16
const std.os.NOTE_CRITICAL: u32 = 32
const std.os.NOTE_BACKGROUND: u32 = 64
const std.os.NOTE_MACH_CONTINUOUS_TIME: u32 = 128
const std.os.NOTE_MACHTIME: u32 = 256
const std.os.NOTE_FFNOP: u32 = 0
const std.os.NOTE_TRIGGER: u32 = 16777216
const std.os.SIGHUP: i32 = 1
const std.os.SIGINT: i32 = 2
const std.os.SIGTERM: i32 = 15
const std.os.SIGTSTP: i32 = if std.os.linux() { 20 } else { 18 }
const std.os.SIGCONT: i32 = if std.os.linux() { 18 } else { 19 }
const std.os.SIGSTOP: i32 = if std.os.linux() { 19 } else { 17 }
const std.os.SIGWINCH: i32 = 28
const std.os.SIGCHLD: i32 = if std.os.linux() { 17 } else { 20 }
const std.os.SIGQUIT: i32 = 3
const std.os.SIGUSR1: i32 = if std.os.linux() { 10 } else { 30 }
const std.os.SIGUSR2: i32 = if std.os.linux() { 12 } else { 31 }
const std.os.SIG_DFL: u64 = 0
const std.os.SIG_IGN: u64 = 1
struct std.os.DarwinSigaction { handler: u64, mask: u32, flags: i32 }
struct std.os.LinuxSigaction { handler: u64, mask: [u64; 16], flags: i32, pad: i32, restorer: u64 }
const std.os.SIG_UNBLOCK: i32 = if std.os.linux() { 1 } else { 2 }
struct std.os.KeventBatch8 { items: [std.os.Kevent64; 8] }
struct std.os.KeventBatch64 { items: [std.os.Kevent64; 64] }
const std.os.KEVENT_FLAG_ERROR_EVENTS: u32 = 2
shareable extern service std.os.KqueueSys
fn std.os.KqueueSys.kqueue() -> i32 fails { std.os.Errno } = "kqueue"
fn std.os.KqueueSys.kevent64_8(kq: i32, changes: std.os.KeventBatch8, nchanges: i32, mut events: std.os.KeventBatch8, nevents: i32, flags: u32, timeout: Option<std.os.Timespec>) -> i32 fails { std.os.Errno } = "kevent64"
fn std.os.KqueueSys.kevent64_64(kq: i32, changes: Option<std.os.KeventBatch8>, nchanges: i32, mut events: std.os.KeventBatch64, nevents: i32, flags: u32, timeout: Option<std.os.Timespec>) -> i32 fails { std.os.Errno } = "kevent64"
fn std.os.KqueueSys.kevent64_one(kq: i32, change: std.os.Kevent64, nchanges: i32, mut receipt: std.os.Kevent64, nevents: i32, flags: u32, timeout: Option<std.os.Timespec>) -> i32 fails { std.os.Errno } = "kevent64"
enum std.os.CpuArch { X86_64, Aarch64 }
struct std.os.UtsName { bytes: [u8; 1536] }
shareable extern service std.os.UnameSys
fn std.os.UnameSys.uname(mut name: std.os.UtsName) -> i32 = "uname"
const std.os.MACHINE_X86_64: [str; 2] = ["x86_64", "amd64"]
const std.os.MACHINE_AARCH64: [str; 2] = ["aarch64", "arm64"]
fn std.os.machine_arch(machine: str) -> Option<std.os.CpuArch>
fn std.os.uts_arch(name: std.os.UtsName) -> Option<std.os.CpuArch>
fn std.os.host_arch_raw() -> Option<std.os.CpuArch>
fn std.os.uname_arch() -> Option<std.os.CpuArch> needs { std.sys.Env }
fn std.os.host_arch() -> Option<std.os.CpuArch> needs { std.sys.Env }
fn std.os.host_cpu() -> std.os.CpuArch
struct std.os.EpollEntry { words: [u32; 4] }
struct std.os.EpollEvents { words: [u32; 256] }
struct std.os.EpollEvents512 { words: [u32; 2048] }
struct std.os.EpollLayout { stride: u64, data_at: u64 }
fn std.os.epoll_layout(arch: std.os.CpuArch) -> std.os.EpollLayout
struct std.os.EventFdBuf { value: u64 }
struct std.os.SignalfdSiginfo { words: [u32; 32] }
const std.os.SYS_EPOLL_PWAIT2: i64 = 441
const std.os.LINUX_SIGSET_BYTES: i64 = 8
shareable extern service std.os.EpollSys
fn std.os.EpollSys.epoll_create1(flags: i32) -> i32 fails { std.os.Errno } = "epoll_create1"
fn std.os.EpollSys.epoll_ctl(ep: i32, op: i32, fd: i32, ev: std.os.EpollEntry) -> i32 fails { std.os.Errno } = "epoll_ctl"
fn std.os.EpollSys.epoll_wait(ep: i32, mut events: std.os.EpollEvents, max: i32, timeout_ms: i32) -> i32 fails { std.os.Errno } = "epoll_wait"
fn std.os.EpollSys.epoll_wait_512(ep: i32, mut events: std.os.EpollEvents512, max: i32, timeout_ms: i32) -> i32 fails { std.os.Errno } = "epoll_wait"
fn std.os.EpollSys.epoll_pwait2_ts_512(nr: i64, ...ep: i64, mut events: std.os.EpollEvents512, max: i64, timeout: std.os.Timespec, sigmask: i64, sigsetsize: i64,) -> i64 fails { std.os.Errno } = "syscall"
fn std.os.EpollSys.eventfd(initval: u32, flags: i32) -> i32 fails { std.os.Errno } = "eventfd"
fn std.os.EpollSys.eventfd_read(fd: i32, mut buf: std.os.EventFdBuf, count: u64) -> i64 fails { std.os.Errno } = "read"
fn std.os.EpollSys.eventfd_write(fd: i32, buf: std.os.EventFdBuf, count: u64) -> i64 fails { std.os.Errno } = "write"
fn std.os.EpollSys.signalfd(fd: i32, mask: std.sys.SigSet, flags: i32) -> i32 fails { std.os.Errno } = "signalfd"
fn std.os.EpollSys.signalfd_read(fd: i32, mut info: std.os.SignalfdSiginfo, count: u64) -> i64 fails { std.os.Errno } = "read"
const std.os.EPOLL_CLOEXEC: i32 = std.os.O_CLOEXEC
const std.os.EPOLL_CTL_ADD: i32 = 1
const std.os.EPOLL_CTL_DEL: i32 = 2
const std.os.EPOLL_CTL_MOD: i32 = 3
const std.os.EPOLLIN: u32 = 1
const std.os.EPOLLOUT: u32 = 4
const std.os.EPOLLERR: u32 = 8
const std.os.EPOLLHUP: u32 = 16
const std.os.EPOLLRDHUP: u32 = 8192
const std.os.EPOLLONESHOT: u32 = 1073741824
const std.os.EPOLLET: u32 = 2147483648
const std.os.CLOCK_MONOTONIC: i32 = if std.os.linux() { 1 } else { 6 }
const std.os.CLOCK_UPTIME_RAW: i32 = 8
const std.os.EFD_CLOEXEC: i32 = std.os.O_CLOEXEC
const std.os.EFD_NONBLOCK: i32 = std.os.O_NONBLOCK
const std.os.EFD_NONBLOCK_CLOEXEC: i32 = std.os.O_CLOEXEC | std.os.O_NONBLOCK
const std.os.SFD_CLOEXEC: i32 = std.os.O_CLOEXEC
const std.os.SFD_NONBLOCK: i32 = std.os.O_NONBLOCK
const std.os.SFD_NONBLOCK_CLOEXEC: i32 = std.os.O_CLOEXEC | std.os.O_NONBLOCK
const std.os.EP_UDATA: u64 = 4294967295
const std.os.EP_FD_LIMIT: u64 = 1073741824
const std.os.EP_FD_MASK: u64 = 1073741823
const std.os.EP_FD_SHIFT: u64 = 32
fn std.os.ep_tag(fd: i32, udata: u64) -> Option<u64>
fn std.os.ep_tag_fd(data: u64) -> i32
fn std.os.ep_tag_udata(data: u64) -> u64
fn std.os.ep_entry_for(arch: std.os.CpuArch, events: u32, data: u64) -> std.os.EpollEntry
fn std.os.ep_event_flags_in(words: [u32], layout: std.os.EpollLayout, index: u64) -> u32
fn std.os.ep_event_data_in(words: [u32], layout: std.os.EpollLayout, index: u64) -> u64
fn std.os.ep_event_flags(buffer: std.os.EpollEvents, layout: std.os.EpollLayout, index: u64) -> u32
fn std.os.ep_event_data(buffer: std.os.EpollEvents, layout: std.os.EpollLayout, index: u64) -> u64
fn std.os.ep_ctl(ep: i32, op: i32, fd: i32, ev: std.os.EpollEntry) -> i32 needs { std.os.EpollSys }
fn std.os.ep_arm_for(arch: std.os.CpuArch, ep: i32, op: i32, fd: i32, events: u32, udata: u64) -> i32 needs { std.os.EpollSys }
fn std.os.ep_apply(ep: i32, c: std.os.Kevent64) -> i32 needs { std.os.EpollSys, std.os.Libc }
fn std.os.ep_apply_for(arch: std.os.CpuArch, ep: i32, c: std.os.Kevent64) -> i32 needs { std.os.EpollSys, std.os.Libc }
fn std.os.ep_kevent(ident: u64, filter: i16, flags: u16, data: i64, udata: u64) -> std.os.Kevent64
fn std.os.epoll_wait_kevents(ep: i32, changes: [std.os.Kevent64], mut events: [std.os.Kevent64], timeout: Option<std.os.Timespec>) -> u64 needs { std.os.EpollSys, std.os.Libc } fails { std.os.Errno }
fn std.os.Kevent64.change(ident: u64, filter: i16, flags: u16, udata: u64) -> std.os.Kevent64
fn std.os.Kevent64.zero() -> std.os.Kevent64
fn std.os.PollFd.new(fd: std.os.BorrowedFd, events: i16) -> std.os.PollFd
fn std.os.poll_batch_fd(fd: std.os.BorrowedFd, events: i16) -> std.os.PollBatch
const std.os.AF_UNIX: i32 = 1
const std.os.UNIX_PATH_MAX: u64 = match std.os.target() { .Linux => 107, .MacOs => 103, .Windows | .Wasm => 0 }
struct std.os.UnixPeer { .. }
fn std.os.UnixPeer.pid(peer: std.os.UnixPeer) -> Option<i32>
fn std.os.UnixPeer.uid(peer: std.os.UnixPeer) -> u32
fn std.os.UnixPeer.gid(peer: std.os.UnixPeer) -> u32
fn std.os.unix_listen(path: str, backlog: i32) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.unix_listen_with_mode(path: str, backlog: i32, mode: u32) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.unix_connect(path: str) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.unix_connect_nonblocking(path: str) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.unix_pair() -> (std.os.Fd, std.os.Fd) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.unix_pair_nonblocking() -> (std.os.Fd, std.os.Fd) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.unix_accept(listener: std.os.Fd) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.unix_peer(fd: std.os.Fd) -> std.os.UnixPeer needs { std.os.Libc } fails { std.os.Errno }
fn std.os.current_euid() -> Option<u32>
fn std.os.current_egid() -> Option<u32>
const std.os.WIN_FD_MAX: u64 = 65536u64
const std.os.WIN_INVALID_HANDLE: u64 = 0xFFFF_FFFF_FFFF_FFFFu64
const std.os.WIN_FD_FLAG_APPEND: u32 = 1u32
const std.os.WIN_FD_FLAG_NONBLOCK: u32 = 2u32
const std.os.WIN_FD_FLAG_RDONLY: u32 = 4u32
const std.os.WIN_FD_FLAG_WRONLY: u32 = 8u32
const std.os.WIN_FD_FLAG_RDWR: u32 = 16u32
const std.os.WIN_FD_FLAG_STDIO: u32 = 32u32
enum std.os.WinFdKind { Null, File, Pipe, Dir, Socket }
fn std.os.with_win32_handle<R>(fd: std.os.BorrowedFd, body: u64 -> R fails E) -> Option<R> fails E
fn std.os.with_win32_socket<R>(fd: std.os.BorrowedFd, body: u64 -> R fails E) -> Option<R> fails E
fn std.num.digit_value(b: u8) -> u8
fn std.num.parse_u64_radix(s: str, radix: u8) -> u64 fails { std.Malformed, std.Overflow } requires radix >= 2 && radix <= 36
fn std.num.parse_u64(s: str) -> u64 fails { std.Malformed, std.Overflow }
fn std.num.parse_i64_bytes(bytes: [u8]) -> i64 fails { std.Malformed, std.Overflow }
fn std.num.parse_i64(s: str) -> i64 fails { std.Malformed, std.Overflow }
fn std.num.parse_i64_radix(s: str, radix: u8) -> i64 fails { std.Malformed, std.Overflow } requires radix >= 2 && radix <= 36
fn std.num.parse_u8(s: str) -> u8 fails { std.Malformed, std.Overflow }
fn std.num.parse_u16(s: str) -> u16 fails { std.Malformed, std.Overflow }
fn std.num.parse_u32(s: str) -> u32 fails { std.Malformed, std.Overflow }
fn std.num.parse_i8(s: str) -> i8 fails { std.Malformed, std.Overflow }
fn std.num.parse_i16(s: str) -> i16 fails { std.Malformed, std.Overflow }
fn std.num.parse_i32(s: str) -> i32 fails { std.Malformed, std.Overflow }
fn std.num.parse_bool(s: str) -> bool fails { std.Malformed }
fn std.f64_from_parts(bytes: [u8], w: u64, exp: i64, sign_bit: u64) -> f64 fails { std.Malformed }
fn std.num.parse_f64_bytes(bytes: [u8]) -> f64 fails { std.Malformed }
fn std.num.parse_f64(s: str) -> f64 fails { std.Malformed }
fn std.num.parse_f32_bytes(bytes: [u8]) -> f32 fails { std.Malformed }
fn std.num.parse_f32(s: str) -> f32 fails { std.Malformed }
enum std.FieldPatch<T> { Unchanged, Clear, Set { value: T } }
fn std.FieldPatch.is_unchanged<T: ?Discard>(p: FieldPatch<T>) -> bool
fn std.FieldPatch.is_clear<T: ?Discard>(p: FieldPatch<T>) -> bool
fn std.FieldPatch.is_set<T: ?Discard>(p: FieldPatch<T>) -> bool
fn std.FieldPatch.apply<T>(move p: FieldPatch<T>, mut target: Option<T>)
fn std.FieldPatch.into_option<T: ?Discard>(move p: FieldPatch<T>) -> Option<Option<T>>
fn std.FieldPatch.from_option<T: ?Discard>(move o: Option<T>) -> FieldPatch<T>
fn std.FieldPatch.map<T: ?Discard, U: ?Discard>(move p: FieldPatch<T>, f: (move T) -> U fails E) -> FieldPatch<U> fails E
fn std.FieldPatch.unwrap_or<T>(move p: FieldPatch<T>, move fallback: T) -> T
impl<T: ?Discard> Default for std.FieldPatch<T>
const std.path.MAX_SYMLINKS: u64 = 40
const std.path.WIN_TEMP_VARS: [str; 3] = ["TEMP", "TMP", "TMPDIR"]
enum std.path.PathFlavor { Posix, Windows }
fn std.path.host_flavor() -> PathFlavor
fn std.path.is_sep_in(flavor: PathFlavor, c: u8) -> bool
enum std.path.WinPrefixKind { Relative, Rooted, DriveRel, DriveAbs, Unc, VerbatimDrive, VerbatimUnc, Verbatim, Device }
struct std.path.WinPrefix { kind: WinPrefixKind, prefix_end: u64, root_end: u64, drive: u8, has_root: bool }
fn std.path.win_kind_is_verbatim(kind: WinPrefixKind) -> bool
fn std.path.win_kind_seps_literal(kind: WinPrefixKind) -> bool
fn std.path.win_is_verbatim_path(p: str) -> bool
fn std.path.parse_win_prefix(b: [u8]) -> WinPrefix
enum std.path.WinLongPrefix { None, Drive, Unc }
fn std.path.win_long_prefix(path: str, utf16_len: u64, has_dot: bool) -> WinLongPrefix
fn std.path.has_win_prefix(p: str) -> bool
fn std.path.is_abs_in(flavor: PathFlavor, p: str) -> bool
fn std.path.is_root_in(flavor: PathFlavor, p: str) -> bool
fn std.path.win_prefix_is_complete(b: [u8], wp: WinPrefix) -> bool
fn std.path.win_trim_end(b: [u8], wp: WinPrefix) -> u64
fn std.path.win_has_parent_segment(b: [u8], wp: WinPrefix) -> bool
fn std.path.win_next_dir_end(b: [u8], from: u64, end: u64, verbatim: bool) -> u64
fn std.path.win_mkdir_ends(b: [u8]) -> Option<std.Vec<u64>>
fn std.path.is_fully_qualified_win(p: str) -> bool
fn std.path.split_paths_in(flavor: PathFlavor, raw: str) -> std.Vec<str>
fn std.path.split_paths(raw: str) -> std.Vec<str>
fn std.path.is_under_in(flavor: PathFlavor, path: str, dir: str) -> bool
fn std.path.trim_dir_in(flavor: PathFlavor, p: str) -> str
fn std.path.temp_base_of_in(flavor: PathFlavor, from_env: str) -> str
fn std.path.join_in(flavor: PathFlavor, base: str, child: str) -> str
fn std.path.parent_view_in(flavor: PathFlavor, p: str) -> std.Option<view str>
fn std.path.parent_in(flavor: PathFlavor, p: str) -> str fails { std.NotFound }
fn std.path.file_name_view_in(flavor: PathFlavor, p: str) -> std.Option<view str>
fn std.path.file_name_in(flavor: PathFlavor, p: str) -> str fails { std.NotFound }
fn std.path.extension_view_in(flavor: PathFlavor, p: str) -> std.Option<view str>
fn std.path.extension_in(flavor: PathFlavor, p: str) -> str fails { std.NotFound }
fn std.path.with_extension_in(flavor: PathFlavor, p: str, ext: str) -> str fails { std.NotFound }
fn std.path.normalize_in(flavor: PathFlavor, p: str) -> str
fn std.path.normalize(p: str) -> str
fn std.path.relative_in(flavor: PathFlavor, base: str, path: str) -> str
fn std.path.relative(base: str, path: str) -> str
struct std.path.ResolveWalk { flavor: PathFlavor, abs: bool, prefix: str, prefix_has_sep: bool, resolved: std.Vec<str>, queue: std.Vec<str>, hops: u64 }
fn std.path.resolve_start_in(flavor: PathFlavor, base: str, path: str) -> ResolveWalk
fn std.path.resolve_start(base: str, path: str) -> ResolveWalk
fn std.path.resolve_next(mut w: ResolveWalk) -> std.Option<str>
fn std.path.resolve_link(mut w: ResolveWalk, target: str, raw_path: str,) fails { std.sys.IoError }
fn std.path.resolve_finish(w: ResolveWalk) -> str
fn std.path.resolve(path: str) -> str needs { std.sys.Fs } fails { std.sys.IoError }
struct std.path.OsPath { .. }
fn std.path.OsPath.new() -> OsPath
fn std.path.OsPath.with_capacity(cap: u64) -> OsPath
fn std.path.OsPath.from_str(s: str) -> OsPath
fn std.path.OsPath.from_bytes(b: [u8]) -> OsPath
fn std.path.OsPath.from_owned_bytes(move raw: std.bytes.Bytes) -> OsPath
fn std.path.OsPath.into_bytes(move p: OsPath) -> std.bytes.Bytes
fn std.path.OsPath.view_of(p: OsPath) -> [u8]
fn std.path.OsPath.len(p: OsPath) -> u64
fn std.path.OsPath.is_empty(p: OsPath) -> bool
fn std.path.OsPath.is_absolute_in(p: OsPath, flavor: PathFlavor) -> bool
fn std.path.OsPath.is_absolute(p: OsPath) -> bool
fn std.path.OsPath.has_nul(p: OsPath) -> bool
fn std.path.OsPath.is_valid_utf8(p: OsPath) -> bool
fn std.path.OsPath.to_str(p: OsPath) -> str fails { std.Malformed }
fn std.path.OsPath.to_str_lossy(p: OsPath) -> str
fn std.path.OsPath.display_safe(p: OsPath) -> str
fn std.path.OsPath.is_dash(p: OsPath) -> bool
fn std.path.OsPath.to_win32_wide(p: OsPath) -> Vec<u16> fails { std.Malformed }
fn std.path.OsPath.to_cstr(p: OsPath) -> std.bytes.Bytes fails { std.Malformed }
fn std.path.OsPath.join_in(p: OsPath, flavor: PathFlavor, seg: [u8]) -> OsPath
fn std.path.OsPath.join(p: OsPath, seg: [u8]) -> OsPath
fn std.path.OsPath.join_str_in(p: OsPath, flavor: PathFlavor, seg: str) -> OsPath
fn std.path.OsPath.join_str(p: OsPath, seg: str) -> OsPath
fn std.path.OsPath.join_path(p: OsPath, other: OsPath) -> OsPath
fn std.path.OsPath.push_in(mut p: OsPath, flavor: PathFlavor, seg: [u8])
fn std.path.OsPath.push(mut p: OsPath, seg: [u8])
fn std.path.OsPath.push_str_in(mut p: OsPath, flavor: PathFlavor, seg: str)
fn std.path.OsPath.push_str(mut p: OsPath, seg: str)
fn std.path.OsPath.push_path(mut p: OsPath, other: OsPath)
fn std.path.OsPath.parent_in(p: OsPath, flavor: PathFlavor) -> Option<[u8]>
fn std.path.OsPath.parent(p: OsPath) -> Option<[u8]>
fn std.path.OsPath.file_name_in(p: OsPath, flavor: PathFlavor) -> Option<[u8]>
fn std.path.OsPath.file_name(p: OsPath) -> Option<[u8]>
fn std.path.OsPath.extension_in(p: OsPath, flavor: PathFlavor) -> Option<[u8]>
fn std.path.OsPath.extension(p: OsPath) -> Option<[u8]>
fn std.path.OsPath.file_stem_in(p: OsPath, flavor: PathFlavor) -> Option<[u8]>
fn std.path.OsPath.file_stem(p: OsPath) -> Option<[u8]>
fn std.path.OsPath.with_extension_in(p: OsPath, flavor: PathFlavor, ext: [u8]) -> Option<OsPath>
fn std.path.OsPath.with_extension(p: OsPath, ext: [u8]) -> Option<OsPath>
fn std.path.OsPath.with_extension_str_in(p: OsPath, flavor: PathFlavor, ext: str) -> Option<OsPath>
fn std.path.OsPath.with_extension_str(p: OsPath, ext: str) -> Option<OsPath>
fn std.path.OsPath.starts_with_bytes(p: OsPath, prefix: [u8]) -> bool
fn std.path.OsPath.ends_with_bytes(p: OsPath, suffix: [u8]) -> bool
fn std.path.OsPath.eq_bytes(p: OsPath, other: [u8]) -> bool
fn std.path.OsPath.normalize_in(p: OsPath, flavor: PathFlavor) -> OsPath
fn std.path.OsPath.normalize(p: OsPath) -> OsPath
impl std.Default for std.path.OsPath
impl std.Eq for std.path.OsPath
impl std.Ord for std.path.OsPath
impl std.Hash for std.path.OsPath
impl std.Show for std.path.OsPath
const std.path.ROOTS: [str; 2] = ["/", "."]
fn std.path.is_root(p: str) -> bool
fn std.path.is_abs(p: str) -> bool
fn std.path.is_normalized(p: str) -> bool
fn std.path.trim_slashes(p: str) -> u64
fn std.path.join(base: str, child: str) -> str
fn std.path.file_name(p: str) -> str fails { NotFound }
fn std.path.parent(p: str) -> str fails { NotFound }
fn std.path.extension(p: str) -> str fails { NotFound }
fn std.path.file_name_view(p: str) -> Option<view str>
fn std.path.parent_view(p: str) -> Option<view str>
fn std.path.extension_view(p: str) -> Option<view str>
fn std.path.with_extension(p: str, ext: str) -> str fails { NotFound }
fn std.perf.thread_id() -> u64 = @intrinsic("current_tid")
fn std.perf.heap_allocs() -> u64 = @intrinsic("heap_allocs")
fn std.perf.heap_bytes() -> u64 = @intrinsic("heap_bytes")
fn std.perf.buffer_copies() -> u64 = @intrinsic("buffer_copies")
fn std.perf.steps() -> u64 = @intrinsic("steps")
fn std.perf.now_ns() -> u64 = @intrinsic("now_ns")
fn std.perf.rss_bytes() -> Option<u64>
struct std.perf.RusageDelta { peak_rss_bytes: Option<u64>, minor_faults: u64, major_faults: u64, voluntary_csw: u64, involuntary_csw: u64, user_ns: u64 = 0u64, sys_ns: u64 = 0u64 }
fn std.perf.wait4_rusage(pid: i32) -> (std.sys.Exit, std.perf.RusageDelta) needs { std.sys.Process } fails { std.os.Errno }
fn std.perf.host_loadavg_1m() -> Option<f64> needs { std.os.Libc }
fn std.perf.peak_rss_bytes() -> Option<u64>
struct std.perf.HwSample { instructions: Option<u64>, cycles: Option<u64>, branch_misses: Option<u64>, cache_misses: Option<u64>, time_enabled: Option<u64> = Option.None, time_running: Option<u64> = Option.None }
fn std.perf.HwSample.empty() -> std.perf.HwSample
fn std.perf.HwSample.any(s: std.perf.HwSample) -> bool
fn std.perf.HwSample.diff(after: std.perf.HwSample, before: std.perf.HwSample) -> std.perf.HwSample
fn std.perf.mux_residency_pct(enabled: Option<u64>, running: Option<u64>) -> Option<f64>
fn std.perf.is_full_mux(enabled: Option<u64>, running: Option<u64>) -> bool
struct std.perf.HwExtended { instructions: Option<u64> = Option.None, cycles: Option<u64> = Option.None, branch_misses: Option<u64> = Option.None, cache_misses: Option<u64> = Option.None, l1d_misses: Option<u64> = Option.None, dtlb_misses: Option<u64> = Option.None, llc_misses: Option<u64> = Option.None, fe_stalls: Option<u64> = Option.None, be_stall_slots: Option<u64> = Option.None, stlf_stalls: Option<u64> = Option.None, be_dispatch_width: u8 = 0u8, time_enabled: Option<u64> = Option.None, time_running: Option<u64> = Option.None }
struct std.perf.HwExtSnap { .. }
fn std.perf.HwExtended.empty() -> std.perf.HwExtended
fn std.perf.HwExtended.diff(after: std.perf.HwExtSnap, before: std.perf.HwExtSnap) -> std.perf.HwExtended
linear struct std.perf.HwCounters { .. }
fn std.perf.HwCounters.none() -> std.perf.HwCounters
fn std.perf.HwCounters.open() -> std.perf.HwCounters
fn std.perf.HwCounters.open_inherited() -> std.perf.HwCounters needs { std.sys.Process }
fn std.perf.HwCounters.read_stlf(hw: std.perf.HwCounters) -> Option<u64>
fn std.perf.HwCounters.open_profile_core() -> std.perf.HwCounters needs { std.sys.Process }
fn std.perf.HwCounters.open_profile_mem() -> std.perf.HwCounters needs { std.sys.Process }
fn std.perf.HwCounters.open_profile_aux() -> std.perf.HwCounters needs { std.sys.Process }
fn std.perf.HwCounters.snap_extended(hw: std.perf.HwCounters) -> std.perf.HwExtSnap
fn std.perf.HwCounters.available(hw: std.perf.HwCounters) -> bool
fn std.perf.HwCounters.read(hw: std.perf.HwCounters) -> std.perf.HwSample
fn std.perf.HwCounters.span(hw: std.perf.HwCounters) -> std.perf.Span
fn std.perf.HwCounters.close(move hw: std.perf.HwCounters)
linear struct std.perf.InstCounter { .. }
fn std.perf.InstCounter.open() -> std.perf.InstCounter
fn std.perf.InstCounter.try_read(c: std.perf.InstCounter) -> Option<u64>
fn std.perf.InstCounter.read(c: std.perf.InstCounter) -> u64
fn std.perf.InstCounter.close(move c: std.perf.InstCounter)
struct std.perf.SpanDelta { elapsed_ns: u64, allocs: u64, rss_delta: Option<i64>, hw: std.perf.HwSample, heap_bytes: u64 = 0u64, buffer_copies: u64 = 0u64 }
linear struct std.perf.Span { .. }
fn std.perf.Span.begin() -> std.perf.Span
fn std.perf.Span.begin_with(hw: std.perf.HwCounters) -> std.perf.Span
fn std.perf.Span.begin_with_rss() -> std.perf.Span needs { std.sys.Process }
fn std.perf.Span.end(move s: std.perf.Span) -> std.perf.SpanDelta
fn std.perf.Span.end_with(move s: std.perf.Span, hw: std.perf.HwCounters) -> std.perf.SpanDelta
struct std.perf.PerfMmap { addr: u64, len: u64, pgoff: u64, path: str }
struct std.perf.PerfIpSample { ip: u64, callchain: Vec<u64> }
struct std.perf.PerfTrace { freq_hz: u64, samples: Vec<std.perf.PerfIpSample>, mmaps: Vec<std.perf.PerfMmap>, lost: u64 }
linear struct std.perf.PerfSampler { .. }
fn std.perf.PerfSampler.open(pid: i32, freq_hz: u64, ring_pages: u64) -> Option<std.perf.PerfSampler> needs { std.sys.Process }
fn std.perf.PerfSampler.drain(s: std.perf.PerfSampler, mut out: std.perf.PerfTrace)
fn std.perf.PerfSampler.close(move s: std.perf.PerfSampler)
fn std.perf.PerfSampler.sample_exec(bin: str, args: Vec<str>, freq_hz: u64, ring_pages: u64) -> Option<std.perf.PerfTrace> needs { std.sys.Process }
const std.perf.BENCH_MAX_FIXED_BATCH_ITERS: u64 = 16_777_216u64
struct std.perf.BenchConfig { target_batch_ns: u64 = 5_000_000u64, warmup_batches: u64 = 3u64, samples: u64 = 15u64, max_batch_iters: u64 = BENCH_MAX_FIXED_BATCH_ITERS, fixed_batch_iters: Option<u64> = Option<u64>.None, bytes_per_iter: Option<u64> = Option<u64>.None }
fn std.perf.BenchConfig.default() -> std.perf.BenchConfig
struct std.perf.BenchStats { samples: u64, iters_per_sample: u64, total_iters: u64, total_ns: u64, min_ns_per_iter: f64, median_ns_per_iter: f64, mean_ns_per_iter: f64, p95_ns_per_iter: f64, max_ns_per_iter: f64, allocs_per_iter: f64, heap_bytes_per_iter: f64 = 0.0, buffer_copies_per_iter: f64 = 0.0 }
struct std.perf.BenchHwStats { instr_per_iter: Option<f64>, cycles_per_iter: Option<f64>, branch_misses_per_iter: Option<f64>, cache_misses_per_iter: Option<f64> }
struct std.perf.BenchReport { name: str, stats: std.perf.BenchStats, bytes_per_iter: Option<u64>, mb_per_sec: Option<f64>, hw: Option<std.perf.BenchHwStats>, rss_bytes: Option<u64>, peak_rss_bytes: Option<u64>, checksum: u64 = 0u64, batch_ns: Vec<u64> = [] }
fn std.perf.BenchReport.to_json(r: std.perf.BenchReport) -> str
struct std.perf.BenchSample { name: str, wall_ns: u64, round: Option<u64> = Option.None, seq: Option<u64> = Option.None, exit_code: Option<i32> = Option.None, stdout_bytes: Option<u64> = Option.None, digest: Option<str> = Option.None, peak_rss_bytes: Option<u64> = Option.None, instructions: Option<u64> = Option.None, cycles: Option<u64> = Option.None, branch_misses: Option<u64> = Option.None, hw_time_enabled: Option<u64> = Option.None, hw_time_running: Option<u64> = Option.None, bytes: Option<u64> = Option.None, coded_bytes: Option<u64> = Option.None }
fn std.perf.BenchSample.with_hw(move s: std.perf.BenchSample, hw: std.perf.HwSample) -> std.perf.BenchSample
fn std.perf.BenchSample.to_json(s: std.perf.BenchSample) -> str
fn std.perf.BenchStats.from_batches(batch_ns: [u64], batch_allocs: [u64], iters_per_sample: u64,) -> std.perf.BenchStats
fn std.perf.BenchHwStats.from_samples(samples: [std.perf.HwSample], iters_per_sample: u64,) -> Option<std.perf.BenchHwStats>
struct std.perf.Bencher { .. }
const std.perf.BENCH_MAX_SAMPLES: u64 = 100_000u64
const std.perf.BENCH_MAX_WARMUP_BATCHES: u64 = 10_000u64
fn std.perf.Bencher.new(name: str) -> std.perf.Bencher
fn std.perf.Bencher.with_config(name: str, cfg: std.perf.BenchConfig) -> std.perf.Bencher
fn std.perf.Bencher.set_bytes_per_iter(mut b: std.perf.Bencher, bytes: u64)
fn std.perf.Bencher.step(mut b: std.perf.Bencher) -> bool
fn std.perf.Bencher.step_hw(mut b: std.perf.Bencher, hw: std.perf.HwCounters) -> bool
fn std.perf.Bencher.finish(b: std.perf.Bencher) -> std.perf.BenchReport
struct std.perf.RatioCi { ci_lo: f64, median: f64, ci_hi: f64 }
fn std.perf.ratio_ci_95(cur_ns: [u64], cur_ips: u64, prev_ns: [u64], prev_ips: u64, scale: f64,) -> Option<std.perf.RatioCi>
enum std.perf.EpochState { Held Released }
struct std.perf.EpochRecord { epoch: u64, owner: str, since_ns: u64, state: std.perf.EpochState }
struct std.perf.EpochLockConfig { stale_after_ns: u64 = 600_000_000_000 }
linear struct std.perf.EpochLock { .. }
struct std.perf.LockBusy { holder: std.perf.EpochRecord }
struct std.perf.LockLost { epoch: u64, top: Option<u64> }
fn std.perf.EpochRecord.is_live(r: std.perf.EpochRecord, now_ns: u64, cfg: std.perf.EpochLockConfig) -> bool
fn std.perf.epoch_lock_name(epoch: u64) -> str
fn std.perf.EpochLock.try_acquire(dir: str, owner: str, cfg: std.perf.EpochLockConfig) -> std.perf.EpochLock needs { std.sys.Fs, std.sys.Clock } fails { std.sys.IoError, std.perf.LockBusy }
fn std.perf.EpochLock.peek(dir: str) -> Option<std.perf.EpochRecord> needs { std.sys.Fs } fails { std.sys.IoError }
fn std.perf.EpochLock.epoch(l: std.perf.EpochLock) -> u64
fn std.perf.EpochLock.renew(mut l: std.perf.EpochLock) needs { std.sys.Fs, std.sys.Clock } fails { std.sys.IoError, std.perf.LockLost }
fn std.perf.EpochLock.release(move l: std.perf.EpochLock) needs { std.sys.Fs, std.sys.Clock } fails { std.sys.IoError, std.perf.LockLost }
fn std.perf.EpochLock.release_quiet(move l: std.perf.EpochLock) needs { std.sys.Fs, std.sys.Clock }
enum std.perf.PairOrder { BaseFirst CandFirst }
fn std.perf.PairOrder.of(pair_idx: u64) -> std.perf.PairOrder
enum std.perf.PairPhase { Warmup Timed }
struct std.perf.PairSlot { phase: std.perf.PairPhase, pair_idx: u64, order: std.perf.PairOrder }
struct std.perf.PairedConfig { pairs: u64 = 20, warmup_pairs: u64 = 2, checkpoint: Option<str> = .None }
struct std.perf.PairedSample { pair_idx: u64, order: std.perf.PairOrder, base_ns: u64, cand_ns: u64 }
fn std.perf.PairedSample.to_jsonl(s: std.perf.PairedSample) -> str
fn std.perf.paired_encode_log(samples: [std.perf.PairedSample]) -> str
fn std.perf.paired_decode_log(text: str, pairs: u64) -> (Vec<std.perf.PairedSample>, bool) fails { std.Malformed }
struct std.perf.PairedRun { .. }
fn std.perf.PairedRun.open(move cfg: std.perf.PairedConfig) -> std.perf.PairedRun needs { std.sys.Fs } fails { std.sys.IoError, std.Malformed }
fn std.perf.PairedRun.next(run: std.perf.PairedRun) -> Option<std.perf.PairSlot>
fn std.perf.PairedRun.record(mut run: std.perf.PairedRun, base_ns: u64, cand_ns: u64) -> Option<std.perf.PairedSample> needs { std.sys.Fs } fails { std.sys.IoError }
fn std.perf.PairedRun.samples(run: std.perf.PairedRun) -> Vec<std.perf.PairedSample>
fn std.perf.PairedRun.report(run: std.perf.PairedRun, verdict: std.perf.stats.VerdictConfig) -> std.perf.PairedReport
struct std.perf.PairedReport { pairs: u64, cand_faster_pairs: u64, base: std.perf.BenchStats, cand: std.perf.BenchStats, median_delta_ns: f64, p95_delta_ns: f64, ratio_ci: Option<std.perf.RatioCi>, verdict: std.perf.stats.PerfVerdict }
fn std.perf.PairedReport.from_samples(samples: [std.perf.PairedSample], verdict: std.perf.stats.VerdictConfig) -> std.perf.PairedReport
fn std.perf.PairedReport.to_json(r: std.perf.PairedReport) -> str
fn std.perf.PairedReport.to_table(r: std.perf.PairedReport) -> str
const std.perf.stats.MAX_BOOTSTRAP_RESAMPLES: u64 = 100_000u64
const std.perf.stats.MAX_CONFIDENCE_PERMILLE: u32 = 999u32
const std.perf.stats.MAX_SCHEDULE_SLOTS: u64 = 1_000_000u64
struct std.perf.stats.Sample { candidate_ns: u64, baseline_ns: u64 }
enum std.perf.stats.InconclusiveReason { InsufficientSamples InvalidSamples OverlappingCi BelowThreshold Noisy Bimodal }
enum std.perf.stats.PerfVerdict { Faster { ratio: f64, ci_lo: f64, ci_hi: f64 } Slower { ratio: f64, ci_lo: f64, ci_hi: f64 } Inconclusive { ratio: f64, ci_lo: f64, ci_hi: f64, reason: InconclusiveReason } }
struct std.perf.stats.VerdictConfig { bootstrap_resamples: u64 = 2000, confidence_permille: u32 = 950, min_effect_permille: u32 = 20, min_samples: u64 = 6, max_relative_iqr: f64 = 0.10, max_relative_mad: f64 = 0.08, max_relative_gap: f64 = 0.10 }
fn std.perf.stats.VerdictConfig.default() -> VerdictConfig
fn std.perf.stats.VerdictConfig.with_confidence(cfg: VerdictConfig, confidence_permille: u32) -> VerdictConfig
fn std.perf.stats.VerdictConfig.with_min_effect(cfg: VerdictConfig, min_effect_permille: u32) -> VerdictConfig
fn std.perf.stats.sort_f64(mut xs: Vec<f64>)
fn std.perf.stats.median_sorted(xs: [f64]) -> f64
fn std.perf.stats.quantile_sorted(xs: [f64], p: f64) -> f64 requires xs.len >= 1u64 && p >= 0.0 && p <= 1.0
fn std.perf.stats.relative_iqr(sorted: [f64], med: f64) -> f64
fn std.perf.stats.relative_mad(sorted: [f64], med: f64) -> f64
fn std.perf.stats.resample_median(sorted: [f64], mut counts: Vec<u64>, mut rng: std.rand.Rng) -> f64 requires sorted.len >= 1u64 && counts.len() >= sorted.len
fn std.perf.stats.PerfVerdict.ratio(v: PerfVerdict) -> f64
fn std.perf.stats.PerfVerdict.ci(v: PerfVerdict) -> (f64, f64)
fn std.perf.stats.PerfVerdict.reason(v: PerfVerdict) -> Option<InconclusiveReason>
fn std.perf.stats.analyze(samples: [Sample], cfg: VerdictConfig) -> PerfVerdict
fn std.perf.stats.analyze_ns(candidate_ns: [u64], baseline_ns: [u64], cfg: VerdictConfig) -> PerfVerdict
fn std.perf.stats.is_bimodal(samples: [Sample], config: VerdictConfig) -> bool
struct std.perf.stats.SpreadSummary { count: u64, median: f64, relative_mad: f64, relative_iqr: f64 }
fn std.perf.stats.summarize_spread_ns(samples: [u64]) -> Option<SpreadSummary>
struct std.perf.stats.AbbaSlot { round: u64, index: u64 }
fn std.perf.stats.abba_order(round: u64) -> (u64, u64)
fn std.perf.stats.build_abba_schedule(num_cmds: u64, rounds: u64) -> Vec<AbbaSlot>
struct std.rand.Rng { state: u64 }
fn std.rand.seeded(seed: u64) -> std.rand.Rng
const std.rand.SPLITMIX_GAMMA: u64 = 11400714819323198485
fn std.rand.splitmix_mix(z: u64) -> u64
fn std.rand.Rng.next(mut r: std.rand.Rng) -> u64
fn std.rand.Rng.below(mut r: std.rand.Rng, n: u64) -> u64 requires n > 0
fn std.rand.Rng.unit(mut r: std.rand.Rng) -> f64
fn std.rand.Rng.unit_f32(mut r: std.rand.Rng) -> f32
fn std.rand.Rng.range_f32(mut r: std.rand.Rng, lo: f32, hi: f32) -> f32
fn std.rand.Rng.range_i32(mut r: std.rand.Rng, lo: i32, hi: i32) -> i32
fn std.rand.Rng.range_f64(mut r: std.rand.Rng, lo: f64, hi: f64) -> f64
fn std.rand.Rng.range_u64(mut r: std.rand.Rng, lo: u64, hi: u64) -> u64
fn std.rand.Rng.range_i64(mut r: std.rand.Rng, lo: i64, hi: i64) -> i64
fn std.rand.Rng.normal(mut r: std.rand.Rng) -> f64
fn std.rand.Rng.normal_f32(mut r: std.rand.Rng) -> f32
fn std.rand.Rng.shuffle<T: ?Discard>(mut r: std.rand.Rng, mut xs: [T])
shareable service std.sys.Random default std.sys.Random.Live
fn std.sys.Random.bytes(n: u64) -> Vec<u8> fails { std.os.Errno }
shareable extern service std.os.RandomSys
fn std.os.RandomSys.getentropy(mut buf: [u8]) -> i32 fails { std.os.Errno } = "getentropy"
layer std.sys.Random.Live: std.sys.Random
layer std.sys.Random.Fixed: std.sys.Random
fn std.rand.stream_bytes(seed: u64, n: u64) -> Vec<u8>
fn std.rand.splitmix_word(seed: u64, k: u64) -> u64
type std.rand.Bound = u64 where self >= 1
fn std.rand.below(n: std.rand.Bound) -> u64 needs { std.sys.Random } fails { std.os.Errno }
enum std.Result<T, E> { Ok { value: T }, Err { error: E } }
fn std.Result.is_ok<T: ?Discard, E: ?Discard>(r: Result<T, E>) -> bool
fn std.Result.value<T: std.Clone, E: ?Discard>(r: Result<T, E>) -> T fails { NotFound }
fn std.Result.ok<T: ?Discard, E>(move r: Result<T, E>) -> Option<T>
fn std.Result.error<T: ?Discard, E: std.Clone>(r: Result<T, E>) -> E fails { NotFound }
fn std.Result.err<T, X: ?Discard>(move r: Result<T, X>) -> Option<X>
fn std.Result.map<T: ?Discard, X: ?Discard, U: ?Discard>(move r: Result<T, X>, f: (move T) -> U fails E) -> Result<U, X> fails E
fn std.Result.map_err<T: ?Discard, X: ?Discard, Y: ?Discard>(move r: Result<T, X>, f: (move X) -> Y fails E) -> Result<T, Y> fails E
fn std.Result.and_then<T: ?Discard, X: ?Discard, U: ?Discard>(move r: Result<T, X>, f: (move T) -> Result<U, X> fails E) -> Result<U, X> fails E
fn std.Result.unwrap_or<T, X>(move r: Result<T, X>, move fallback: T) -> T
fn std.Result.unwrap_or_else<T: ?Discard, X: ?Discard>(move r: Result<T, X>, f: (move X) -> T fails E) -> T fails E
impl<T: std.Show + ?Discard, E: std.Show + ?Discard> std.Show for Result<T, E>
fn std.dbg_site() -> u64 = @intrinsic("site_here")
fn std.dbg<T: std.Show + ?Discard>(move x: T, site: u64) -> T
struct std.os.Timespec { sec: i64, nsec: i64 }
fn std.os.term_exit_enter_raw(input: i32, output: i32) -> i32 needs { std.os.Libc }
fn std.os.term_exit_abort_enter() -> i32 needs { std.os.Libc }
fn std.os.term_exit_write_bounded(fd: i32, buf: [u8], budget_ms: u64,) -> i32 needs { std.os.Libc }
fn std.os.term_exit_write_owned_once(fd: i32, buf: [u8]) -> (i64, i32) needs { std.os.Libc }
fn std.os.term_exit_read_owned_once(fd: i32, mut buf: [u8],) -> (i64, i32) needs { std.os.Libc }
fn std.os.term_exit_step_for(fd: i32, allow_raw: i32, on: [u8], off: [u8]) -> i32 needs { std.os.Libc }
fn std.os.term_exit_set_prop_for(fd: i32, id: i32, allow_raw: i32, on: [u8], off: [u8]) -> i32 needs { std.os.Libc }
fn std.os.term_exit_finish_for(fd: i32, allow_raw: i32) -> i32 needs { std.os.Libc }
fn std.os.term_exit_replay_resume() -> i32 needs { std.os.Libc }
fn std.os.term_exit_take_resumed() -> i32 needs { std.os.Libc }
fn std.os.term_exit_resume_err() -> i32 needs { std.os.Libc }
fn std.os.term_exit_owns_out_fd(fd: i32) -> i32 needs { std.os.Libc }
fn std.os.term_exit_wait_watch_tty(fd: i32, extra_fd: i32, owner_in: i32, owner_out: i32) -> i32 needs { std.os.Libc }
fn std.os.term_exit_resume_err_for(fd: i32) -> i32 needs { std.os.Libc }
fn std.os.term_exit_resume_err_for_wait(fd: i32, extra_fd: i32) -> i32 needs { std.os.Libc }
service std.os.TermExitBridge
fn std.os.TermExitBridge.enter_raw(input: i32, output: i32) -> i32
fn std.os.TermExitBridge.abort_enter() -> i32
fn std.os.TermExitBridge.write_owned_once(fd: i32, buf: [u8]) -> (i64, i32)
fn std.os.TermExitBridge.read_owned_once(fd: i32, mut buf: [u8]) -> (i64, i32)
service std.os.TermWaitBridge
fn std.os.TermWaitBridge.take_resumed() -> i32
fn std.os.TermWaitBridge.resume_err_for(fd: i32) -> i32
fn std.os.TermWaitBridge.resume_err_for_wait(fd: i32, extra_fd: i32) -> i32
fn std.os.TermWaitBridge.wait_watch_tty(fd: i32, extra_fd: i32, owner_in: i32, owner_out: i32) -> i32
struct std.os.TermWakeHandle { priv gen: u64 }
fn std.os.TermWakeHandle.inert() -> std.os.TermWakeHandle
fn std.os.TermWakeHandle.is_valid(h: std.os.TermWakeHandle) -> bool
fn std.os.TermWakeHandle.to_u64(h: std.os.TermWakeHandle) -> u64
fn std.os.term_wake_open() -> (std.os.TermWakeHandle, i32) needs { std.os.Libc }
fn std.os.term_wake_close() -> i32 needs { std.os.Libc }
fn std.os.term_leave(input: i32) -> i32 needs { std.os.Libc }
fn std.os.term_abort() -> i32 needs { std.os.Libc, std.os.TermExitBridge }
fn std.os.term_enter(input: i32, output: i32) -> i32 needs { std.os.Libc, std.os.TermExitBridge }
fn std.os.term_poll(fd: i32, events: i16, timeout_ms: i32) -> i32 needs { std.os.Libc }
fn std.os.term_wait_for(fd: i32, owner_in: i32, owner_out: i32, ns: i64) -> i32 needs { std.os.Libc, std.os.TermWaitBridge }
fn std.os.term_wait(fd: i32, ns: i64) -> i32 needs { std.os.Libc, std.os.TermWaitBridge }
fn std.os.term_wait_ex_for(fd: i32, extra_fd: i32, owner_in: i32, owner_out: i32, ns: i64) -> i32 needs { std.os.Libc, std.os.TermWaitBridge }
fn std.os.term_wait_ex(fd: i32, extra_fd: i32, ns: i64) -> i32 needs { std.os.Libc, std.os.TermWaitBridge }
fn std.os.term_winsize(fd: i32) -> std.sys.Winsize needs { std.os.Libc } fails { std.os.Errno }
fn std.os.term_write_once(fd: i32, buf: [u8]) -> i64 needs { std.os.Libc, std.os.TermExitBridge }
fn std.os.term_read_once(fd: i32, mut buf: [u8]) -> i64 needs { std.os.Libc, std.os.TermExitBridge }
fn std.os.term_win_exit_write_bounded(out_handle: u64, buf: [u8], budget_ms: u32) -> i32 needs { std.os.Libc }
fn std.os.term_win_exit_arm(in_handle: u64, out_handle: u64, in_mode: u32, out_mode: u32, in_cp: u32, out_cp: u32,) -> i32 needs { std.os.Libc }
fn std.os.term_win_exit_begin_op() -> i32 needs { std.os.Libc }
fn std.os.term_win_exit_end_op() -> i32 needs { std.os.Libc }
fn std.os.term_win_exit_set_undo(buf: [u8]) -> i32 needs { std.os.Libc }
fn std.os.term_win_exit_disarm() -> i32 needs { std.os.Libc }
shareable service std.sim.TapeCtrl
fn std.sim.TapeCtrl.seed(seed: u64)
fn std.sim.TapeCtrl.load(draws: Vec<u64>)
fn std.sim.TapeCtrl.load_strict(draws: Vec<u64>)
fn std.sim.TapeCtrl.load_tape(move tape: std.Tape)
fn std.sim.TapeCtrl.take_tape() -> (std.Tape, u64)
fn std.sim.TapeCtrl.put_tape(move tape: std.Tape, token: u64)
fn std.sim.TapeCtrl.record_sometimes(label: str, cond: bool)
fn std.sim.TapeCtrl.enter_gen(move tape: std.Tape) -> (std.Tape, u64)
fn std.sim.TapeCtrl.leave_gen(move prev: std.Tape, lease_id: u64) -> (std.Tape, Vec<std.gen.SometimesEvent>)
fn std.sim.TapeCtrl.pick(n: u64) -> u64
fn std.sim.TapeCtrl.uint_span(lo: u64, hi: u64) -> u64
fn std.sim.TapeCtrl.draws() -> Vec<u64>
fn std.sim.TapeCtrl.check_exact() -> Option<str>
fn std.sim.TapeCtrl.replay_token(suite: str, seed: u64) -> str
layer std.sim.SimTapeStore(): TapeCtrl
layer std.Gen.FromTape: std.Gen needs { TapeCtrl }
struct std.sim.ClockState { mono_ns: u64, wall_base_ns: i64, wall_skew_ns: i64, auto_step_ns: u64, sleeps: u64 }
shareable service std.sim.ClockCtrl
fn std.sim.ClockCtrl.now_ns() -> u64
fn std.sim.ClockCtrl.peek_ns() -> u64
fn std.sim.ClockCtrl.wall_now() -> std.time.Timestamp
fn std.sim.ClockCtrl.advance(ns: u64)
fn std.sim.ClockCtrl.set_mono(ns: u64)
fn std.sim.ClockCtrl.set_wall_base(ns: i64)
fn std.sim.ClockCtrl.set_wall_skew(skew_ns: i64)
fn std.sim.ClockCtrl.set_step(step_ns: u64)
fn std.sim.ClockCtrl.sleep(ns: u64)
fn std.sim.ClockCtrl.sleeps() -> u64
fn std.sim.ClockCtrl.reset()
layer std.sim.SimClockStore(): ClockCtrl
layer std.sim.SimClock: std.sys.Clock needs { ClockCtrl }
layer std.sim.SimRandom: std.sys.Random needs { TapeCtrl }
struct std.sim.EnvState { .. }
shareable service std.sim.EnvCtrl
fn std.sim.EnvCtrl.set(name: str, value: str)
fn std.sim.EnvCtrl.push_arg(a: str)
fn std.sim.EnvCtrl.set_hostname(h: str)
fn std.sim.EnvCtrl.var(name: str) -> Option<str>
fn std.sim.EnvCtrl.var_bytes(name: str) -> Option<std.bytes.Bytes>
fn std.sim.EnvCtrl.vars_bytes() -> Vec<std.sys.EnvEntryBytes>
fn std.sim.EnvCtrl.arg(i: u64) -> Option<str>
fn std.sim.EnvCtrl.arg_bytes(i: u64) -> Option<std.bytes.Bytes>
fn std.sim.EnvCtrl.hostname() -> str fails { std.sys.IoError }
layer std.sim.SimEnvStore(): EnvCtrl
layer std.sim.SimSysEnv: std.sys.Env needs { EnvCtrl }
layer std.sim.SimHost = { SimClock, SimRandom, std.sys.SimFs, SimNet, SimPoll, SimSysEnv, std.sys.Stdio.Null, std.sys.Process.Test }
struct std.sim.Env {}
fn std.sim.Env.seed(seed: u64) needs { TapeCtrl, ClockCtrl, NetCtrl }
fn std.sim.Env.replay(draws: Vec<u64>) needs { TapeCtrl, ClockCtrl, NetCtrl }
fn std.sim.Env.replay_strict(draws: Vec<u64>) needs { TapeCtrl, ClockCtrl, NetCtrl }
linear struct std.sim.GenLease { .. }
fn std.sim.Env.open_gen() -> GenLease needs { TapeCtrl, std.Gen }
fn std.sim.Env.close_gen(move lease: GenLease) needs { TapeCtrl, std.Gen }
fn std.sim.Env.draws() -> Vec<u64> needs { TapeCtrl }
fn std.sim.Env.check_exact() -> Option<str> needs { TapeCtrl }
fn std.sim.Env.replay_token(suite: str, seed: u64) -> str needs { TapeCtrl }
fn std.sim.Env.now_ns() -> u64 needs { ClockCtrl }
fn std.sim.Env.advance(d: std.time.Duration) needs { ClockCtrl, NetCtrl }
fn std.sim.Env.advance_ns(ns: u64) needs { ClockCtrl, NetCtrl }
fn std.sim.Env.set_net_faults(faults: NetFaults) needs { NetCtrl }
fn std.sim.Env.partition(from: Endpoint, to: Endpoint) needs { NetCtrl }
fn std.sim.Env.partition_both(a: Endpoint, b: Endpoint) needs { NetCtrl }
fn std.sim.Env.heal(from: Endpoint, to: Endpoint) needs { NetCtrl }
fn std.sim.Env.heal_both(a: Endpoint, b: Endpoint) needs { NetCtrl }
fn std.sim.Env.heal_all() needs { NetCtrl }
fn std.sim.Env.step_partition(a: Endpoint, b: Endpoint, flip_one_in: u64) -> bool needs { NetCtrl, TapeCtrl }
fn std.sim.Env.disk_crash() needs { Disk, TapeCtrl }
fn std.sim.Env.disk_faults(f: SimFsFaults) needs { Disk }
fn std.sim.Env.disk_faults_from_tape(max_eio_op: u64, max_space: u64) needs { Disk, TapeCtrl }
fn std.sim.Env.set_var(name: str, value: str) needs { EnvCtrl }
fn std.sim.Env.push_arg(a: str) needs { EnvCtrl }
fn std.sim.Env.set_hostname(h: str) needs { EnvCtrl }
struct std.sim.SimFsFaults { eio_at: u64, space: u64, eintr_mask: u64 = 0, read_eio_at: u64 = 0, meta_eio_at: u64 = 0, short_write_at: u64 = 0, drop_dirty_on_sync_eio: bool = false, ordered_volatile: bool = false, subsector_tear: bool = false }
enum std.sim.SimLock { Free, Shared, Exclusive }
struct std.sim.SimRangeLock { slot: u64, id: u64, start: u64, len: u64, exclusive: bool }
struct std.sim.SimFd { path: str, id: u64, dir: bool, pos: u64, how: std.sys.OpenHow, lock: std.sim.SimLock }
struct std.sim.SimRename { from: str, id: u64, seq: u64 = 0u64, from_origin: bool = false, is_link: bool = false }
struct std.sim.SimExchange { id_a: u64, id_b: u64, dir_a: str, dir_b: str, seq: u64 = 0u64 }
struct std.sim.SimOrigin { from: str, cur: str, id: u64, seq: u64 = 0u64 }
struct std.sim.SimBarrier { epoch: u64, live: std.sim.MemTree, ino: Map<str, u64>, pending: Vec<std.sim.SimRename>, pending_exchanges: Vec<std.sim.SimExchange> = Vec.new<std.sim.SimExchange>(), same_parent_origins: Vec<std.sim.SimOrigin> = Vec.new<std.sim.SimOrigin>(), next_seq: u64 = 1u64, dir: str, id: u64, bytes: Vec<u8>, mtime_by_id: Map<u64, i64> = Map.new<u64, i64>(), dir_mtime: Option<i64> = Option.None, mtime: Option<i64> = Option.None }
struct std.sim.SimFs { live: std.sim.MemTree, disk: std.sim.MemTree, ino: Map<str, u64>, disk_ino: Map<str, u64>, disk_link_ino: Map<str, u64> = Map.new<str, u64>(), disk_dir_ino: Map<str, u64> = Map.new<str, u64>(), synced: Map<u64, Vec<u8>>, files_by_id: Map<u64, Vec<u8>>, mtime_by_id: Map<u64, i64> = Map.new<u64, i64>(), disk_mtime: Map<u64, i64> = Map.new<u64, i64>(), clock_ns: i64 = 0i64, pending: Vec<std.sim.SimRename>, pending_exchanges: Vec<std.sim.SimExchange> = Vec.new<std.sim.SimExchange>(), same_parent_origins: Vec<std.sim.SimOrigin> = Vec.new<std.sim.SimOrigin>(), next_seq: u64 = 1u64, fds: Vec<Option<std.sim.SimFd>>, free_fds: Vec<u64> = Vec.new<u64>(), diverged_inodes: Set<u64> = Set.new<u64>(), has_unlinked_open: bool = false, ranges: Vec<std.sim.SimRangeLock> = Vec.new(), next_id: u64, ops: u64, faults: std.sim.SimFsFaults, read_ops: u64 = 0, meta_ops: u64 = 0, eintr_ops: u64 = 0, write_ops: u64 = 0, ordered_epoch: u64 = 0, barriers: Vec<std.sim.SimBarrier> = Vec.new<std.sim.SimBarrier>(), edges: u64 = 0, cut_at: u64 = 0, cut_before: bool = false, cut_hit: bool = false, .. }
fn std.sim.sim_fs(faults: std.sim.SimFsFaults) -> std.sim.SimFs
enum std.sim.SimOp { Read { path: str }, Write { path: str, bytes: Vec<u8> }, List { path: str }, Stat { path: str }, Remove { path: str }, Rename { from: str, to: str }, Exchange { from: str, to: str }, Link { from: str, to: str }, Symlink { target: str, link: str }, SetTimes { path: str, atime: std.sys.FileTime, mtime: std.sys.FileTime, follow: bool }, CreateDir { path: str }, ReadLink { path: str }, Resolve { path: str }, Exists { path: str }, MakeDirAll { path: str }, RemoveTree { path: str }, Open { path: str, how: std.sys.OpenHow }, ReadSome { fd: i32 }, ReadSomeMax { fd: i32, max_bytes: u64 }, ReadAt { fd: i32, at: u64, len: u64 }, WriteAt { fd: i32, at: u64, bytes: Vec<u8> }, WriteFd { fd: i32, bytes: Vec<u8> }, Sync { fd: i32 }, SyncAs { fd: i32, mode: std.os.SyncMode }, OrderedVolatile, Lock { fd: i32, how: std.os.FlockMode }, StatFd { fd: i32 }, Truncate { fd: i32, len: u64 }, SetTimesFd { fd: i32, atime: std.sys.FileTime, mtime: std.sys.FileTime }, Close { fd: i32 }, Reset, Cut { at: u64, before: bool }, CutState, CutCrash { seed: u64 }, Dump }
enum std.sim.SimOut { Done, Bytes { bytes: Vec<u8> }, Text { text: str }, Entries { entries: Vec<std.sys.DirEntry> }, Meta { stat: std.sys.Stat }, Flag { yes: bool }, Fd { raw: i32 }, Cut { edges: u64, hit: bool }, Files { files: Vec<(str, Vec<u8>)> } }
const std.sim.CUT_ERRNO: i32 = 91
const std.sim.CUT_CRASH_SEEDS: u64 = 16u64
fn std.sim.sim_fs_run(mut fs: std.sim.SimFs, op: std.sim.SimOp) -> std.sim.SimOut fails { std.sys.IoError }
fn std.sim.mem_tree_drop_ranges(mut ranges: Vec<std.sim.SimRangeLock>, slot: u64)
fn std.sim.mem_tree_lock(mut fds: Vec<Option<std.sim.SimFd>>, mut ranges: Vec<std.sim.SimRangeLock>, move d: std.sim.SimFd, slot: u64, how: std.os.FlockMode,) fails { std.sys.IoError }
fn std.sim.mem_tree_bind(mut ino: Map<str, u64>, mut next_id: u64, p: str) -> u64
fn std.sim.mem_tree_nlink(ino: Map<str, u64>, id: u64) -> u64
struct std.sim.MemTreeOpened { path: str, id: u64, existed: bool, is_dir: bool, raw: i32 }
fn std.sim.mem_tree_open(mut tree: std.sim.MemTree, mut ino: Map<str, u64>, mut next_id: u64, mut fds: Vec<Option<std.sim.SimFd>>, path: str, how: std.sys.OpenHow,) -> std.sim.MemTreeOpened fails { std.sys.IoError }
fn std.sim.sim_fs_crash(mut fs: std.sim.SimFs, seed: u64)
fn std.sim.sim_fs_faults_from(mut t: std.Tape, max_eio_op: u64, max_space: u64) -> std.sim.SimFsFaults
fn std.sim.sim_fs_crash_from(mut fs: std.sim.SimFs, mut t: std.Tape)
shareable service std.sim.Disk
fn std.sim.Disk.run(op: std.sim.SimOp) -> std.sim.SimOut fails { std.sys.IoError }
fn std.sim.Disk.crash(seed: u64)
fn std.sim.Disk.crash_from(mut t: std.Tape)
fn std.sim.Disk.faults(f: std.sim.SimFsFaults)
fn std.sim.Disk.faults_from(mut t: std.Tape, max_eio_op: u64, max_space: u64)
layer std.sim.SimDisk(): std.sim.Disk
service std.sim.CutSweepTarget
fn std.sim.CutSweepTarget.setup() fails { std.sys.IoError }
fn std.sim.CutSweepTarget.run() fails { std.sys.IoError }
fn std.sim.CutSweepTarget.verify() -> bool fails { std.sys.IoError }
struct std.sim.CutSweep { edges: u64, checks: u64, passed: bool, baseline_ok: bool, first_bad_at: u64, first_bad_before: bool }
fn std.sim.CutSweep.passed(s: std.sim.CutSweep) -> bool
fn std.sim.CutSweep.edges(s: std.sim.CutSweep) -> u64
fn std.sim.CutSweep.checks(s: std.sim.CutSweep) -> u64
fn std.sim.CutSweep.baseline(s: std.sim.CutSweep) -> bool
fn std.sim.CutSweep.first_bad(s: std.sim.CutSweep) -> (u64, bool)
fn std.sim.sim_fs_cut_sweep() -> std.sim.CutSweep needs { std.sim.Disk, std.sim.CutSweepTarget } fails { std.sys.IoError }
layer std.sys.SimFs: std.sys.Fs needs { std.sim.Disk }
enum std.sim.MemTreeCopyNeed { Stat { is_to: bool, allow_missing: bool }, Resolve { is_to: bool }, Ready { to_abs: str } }
enum std.sim.MemTreeCopyStage { TrailFrom, TrailTo, Src, Dst { src_inode: u64 }, ResolveFrom, ResolveTo { from_abs: str }, Done }
struct std.sim.MemTreeCopy { fail_if_exists: bool, stage: std.sim.MemTreeCopyStage, same_inode: bool = false }
fn std.sim.mem_tree_copy_start(from: str, to: str, opts: std.sys.CopyOptions,) -> (std.sim.MemTreeCopy, std.sim.MemTreeCopyNeed) fails { std.sys.IoError }
fn std.sim.mem_tree_copy_stat(mut c: std.sim.MemTreeCopy, from: str, to: str, got: Option<std.sys.Stat>,) -> std.sim.MemTreeCopyNeed fails { std.sys.IoError }
fn std.sim.mem_tree_copy_resolved(mut c: std.sim.MemTreeCopy, to: str, move resolved: str,) -> std.sim.MemTreeCopyNeed fails { std.sys.IoError }
struct std.sim.MemTree { files: Map<str, Vec<u8>>, dirs: Set<str>, links: Map<str, str> }
fn std.sim.mem_tree() -> std.sim.MemTree
fn std.sim.mem_tree_has_nul(s: str) -> bool
fn std.sim.mem_tree_norm(path: str) -> str fails { std.sys.IoError }
fn std.sim.mem_tree_has_trailing_slash(path: str) -> bool
fn std.sim.mem_tree_has_dot_leaf(path: str) -> bool
fn std.sim.mem_tree_walk(fs: std.sim.MemTree, raw_path: str, require_dir_if_slash: bool) -> str fails { std.sys.IoError }
fn std.sim.mem_tree_walk_follow(fs: std.sim.MemTree, raw_path: str) -> str fails { std.sys.IoError }
fn std.sim.mem_tree_require_parent(fs: std.sim.MemTree, raw_path: str, norm: str) fails { std.sys.IoError }
fn std.sim.mem_tree_symlink(mut fs: std.sim.MemTree, link_path: str, target: str) fails { std.sys.IoError }
fn std.sim.mem_tree_set_times_key(fs: std.sim.MemTree, path: str, follow: bool) -> str fails { std.sys.IoError }
fn std.sim.mem_tree_resolve_mtime(mut clock_ns: i64, mtime: std.sys.FileTime) -> Option<i64>
fn std.sim.mem_tree_store_mtime(mut mtimes: Map<u64, i64>, id: u64, ns: i64)
fn std.sim.mem_tree_get_mtime(mtimes: Map<u64, i64>, id: u64) -> std.time.Timestamp
fn std.sim.mem_tree_read(fs: std.sim.MemTree, path: str) -> Vec<u8> fails { std.sys.IoError }
fn std.sim.mem_tree_collect_children(keys: Vec<str>, dir: str, kind: std.sys.FileKind, mut out: Vec<std.sys.DirEntry>)
fn std.sim.mem_tree_read_into(fs: std.sim.MemTree, path: str, mut into: std.bytes.Bytes) fails { std.sys.IoError }
fn std.sim.mem_tree_read_text(fs: std.sim.MemTree, path: str) -> str fails { std.sys.IoError, std.Malformed }
fn std.sim.mem_tree_text(bytes: Vec<u8>) -> str fails { std.Malformed }
fn std.sim.mem_tree_write(mut fs: std.sim.MemTree, path: str, bytes: Vec<u8>) fails { std.sys.IoError }
fn std.sim.mem_tree_list(fs: std.sim.MemTree, dir: str) -> Vec<std.sys.DirEntry> fails { std.sys.IoError }
fn std.sim.mem_tree_stat_key(fs: std.sim.MemTree, path: str) -> (std.sys.Stat, str) fails { std.sys.IoError }
fn std.sim.mem_tree_stat(fs: std.sim.MemTree, path: str) -> std.sys.Stat fails { std.sys.IoError }
fn std.sim.mem_tree_remove(mut fs: std.sim.MemTree, path: str) fails { std.sys.IoError }
fn std.sim.mem_tree_moved(k: str, f: str, t: str) -> str
fn std.sim.mem_tree_rename(mut fs: std.sim.MemTree, from: str, to: str) fails { std.sys.IoError }
fn std.sim.mem_tree_exchange(mut fs: std.sim.MemTree, from: str, to: str) fails { std.sys.IoError }
fn std.sim.mem_tree_exchange_with_ino(mut fs: std.sim.MemTree, mut ino: Map<str, u64>, from: str, to: str) fails { std.sys.IoError }
fn std.sim.mem_tree_create_dir(mut fs: std.sim.MemTree, path: str) fails { std.sys.IoError }
fn std.sim.mem_tree_exists(fs: std.sim.MemTree, path: str) -> bool fails { std.sys.IoError }
fn std.sim.mem_tree_make_dir_all(mut fs: std.sim.MemTree, path: str) fails { std.sys.IoError }
fn std.sim.mem_tree_under(key: str, dir: str) -> bool
fn std.sim.mem_tree_remove_tree(mut fs: std.sim.MemTree, path: str) fails { std.sys.IoError }
fn std.sim.mem_tree_read_link(fs: std.sim.MemTree, path: str) -> str fails { std.sys.IoError }
fn std.sim.mem_tree_resolve(fs: std.sim.MemTree, path: str) -> str fails { std.sys.IoError }
const std.sim.SIMNET_EPHEMERAL_BASE: u16 = 49152
const std.sim.SIMNET_LOOPBACK: u32 = 0x7f000001
const std.sim.SIMNET_LOOPBACK_V6: std.sys.Ipv6Addr = std.sys.Ipv6Addr { hi: 0u64, lo: 1u64 }
struct std.sim.Endpoint { addr: u32, port: u16 }
fn std.sim.Endpoint.any() -> Endpoint
fn std.sim.Endpoint.host(addr: u32) -> Endpoint
fn std.sim.Endpoint.of(addr: u32, port: u16) -> Endpoint
fn std.sim.Endpoint.loopback(port: u16) -> Endpoint
struct std.sim.Partition { from: Endpoint, to: Endpoint }
struct std.sim.NetFaults { short_io: bool = false, eagain_one_in: u64 = 0, reset_one_in: u64 = 0, base_delay_ns: u64 = 0, max_jitter_ns: u64 = 0, drop_one_in: u64 = 0, connect_timeout_one_in: u64 = 0 }
fn std.sim.NetFaults.none() -> NetFaults
struct std.sim.NetDecision { short_limit: u64 = 0, inject_eagain: bool = false, inject_reset: bool = false, drop_chunk: bool = false, delay_ns: u64 = 0 }
struct std.sim.NetState { .. }
fn std.sim.simnet_slot_gen(st: NetState, fd: i32) -> Option<u64>
fn std.sim.simnet_track_poll_reg_op(mut st: NetState, poller_id: u64, fd: i32)
fn std.sim.simnet_untrack_poll_reg_op(mut st: NetState, poller_id: u64, fd: i32)
fn std.sim.simnet_has_poll_reg_op(st: NetState, poller_id: u64, fd: i32) -> bool
fn std.sim.simnet_poll_fds_op(st: NetState, poller_id: u64) -> Vec<i32>
shareable service std.sim.NetCtrl
fn std.sim.NetCtrl.socket(family: std.sys.IpFamily, kind: std.sys.SockKind) -> i32 fails { std.sys.IoError }
fn std.sim.NetCtrl.listen(addr: std.sys.SocketAddr, options: std.sys.ListenOptions) -> i32 fails { std.sys.IoError }
fn std.sim.NetCtrl.accept(listener: i32, nonblocking_client: bool, now_ns: u64, inject_eagain: bool) -> i32 fails { std.sys.IoError }
fn std.sim.NetCtrl.connect(addr: std.sys.SocketAddr, now_ns: u64, force_timeout: bool) -> i32 fails { std.sys.IoError }
fn std.sim.NetCtrl.connect_start(_addr: std.sys.SocketAddr, _now_ns: u64, _force_timeout: bool, _delay_ns: u64) -> (i32, bool) fails { std.sys.IoError }
fn std.sim.NetCtrl.connect_finish(_fd: i32, _now_ns: u64) fails { std.sys.IoError }
fn std.sim.NetCtrl.set_nonblocking(fd: i32, on: bool) fails { std.sys.IoError }
fn std.sim.NetCtrl.is_nonblocking(fd: i32) -> bool
fn std.sim.NetCtrl.local_port(fd: i32) -> u16 fails { std.sys.IoError }
fn std.sim.NetCtrl.send_chunk(fd: i32, bytes: Vec<u8>, now_ns: u64, dec: NetDecision) -> u64 fails { std.sys.IoError }
fn std.sim.NetCtrl.recv_chunk(fd: i32, max_len: u64, now_ns: u64, dec: NetDecision) -> Vec<u8> fails { std.sys.IoError }
fn std.sim.NetCtrl.readable(fd: i32, now_ns: u64) -> u64 fails { std.sys.IoError }
fn std.sim.NetCtrl.shutdown_write(fd: i32, now_ns: u64, delay_ns: u64) fails { std.sys.IoError }
fn std.sim.NetCtrl.bind(fd: i32, addr: std.sys.SocketAddr) fails { std.sys.IoError }
fn std.sim.NetCtrl.send_to(fd: i32, addr: std.sys.SocketAddr, bytes: Vec<u8>, now_ns: u64, dec: NetDecision) -> u64 fails { std.sys.IoError }
fn std.sim.NetCtrl.recv_from(fd: i32, max_len: u64, now_ns: u64, dec: NetDecision) -> (std.sys.DatagramInfo, Vec<u8>) fails { std.sys.IoError }
fn std.sim.NetCtrl.connect_fd(_fd: i32, _addr: std.sys.SocketAddr, _now_ns: u64, _force_timeout: bool) fails { std.sys.IoError }
fn std.sim.NetCtrl.is_connected_dgram(_fd: i32) -> bool
fn std.sim.NetCtrl.is_unbound_stream(_fd: i32, _family: std.sys.IpFamily) -> bool
fn std.sim.NetCtrl.close(fd: i32, now_ns: u64) fails { std.sys.IoError }
fn std.sim.NetCtrl.deliver_due(now_ns: u64)
fn std.sim.NetCtrl.next_delivery_ns() -> Option<u64>
fn std.sim.NetCtrl.alloc_poller_id() -> u64
fn std.sim.NetCtrl.live_pollers() -> Vec<u64>
fn std.sim.NetCtrl.close_poller(poller_id: u64)
fn std.sim.NetCtrl.track_poll_reg(poller_id: u64, fd: i32)
fn std.sim.NetCtrl.untrack_poll_reg(poller_id: u64, fd: i32)
fn std.sim.NetCtrl.has_poll_reg(poller_id: u64, fd: i32) -> bool
fn std.sim.NetCtrl.untrack_edge(poller_id: u64, fd: i32)
fn std.sim.NetCtrl.poll_fds(poller_id: u64) -> Vec<i32>
fn std.sim.NetCtrl.poll_ready(poller_id: u64, fd: i32, interest: std.sys.Interest, consume_edge: bool) -> std.sys.ReadySet
fn std.sim.NetCtrl.faults() -> NetFaults
fn std.sim.NetCtrl.set_faults(f: NetFaults)
fn std.sim.NetCtrl.partition(from: Endpoint, to: Endpoint)
fn std.sim.NetCtrl.partition_both(a: Endpoint, b: Endpoint)
fn std.sim.NetCtrl.heal(from: Endpoint, to: Endpoint)
fn std.sim.NetCtrl.heal_both(a: Endpoint, b: Endpoint)
fn std.sim.NetCtrl.heal_all()
fn std.sim.NetCtrl.is_partitioned(src_addr: u32, src_port: u16, dst_addr: u32, dst_port: u16) -> bool
fn std.sim.NetCtrl.reset_socket(fd: i32) fails { std.sys.IoError }
fn std.sim.NetCtrl.open_socket_count() -> u64
fn std.sim.NetCtrl.in_flight_count() -> u64
fn std.sim.NetCtrl.partition_count() -> u64
fn std.sim.NetCtrl.reset()
layer std.sim.SimNetStore(): NetCtrl
fn std.sim.tape_partition_step(a: Endpoint, b: Endpoint, flip_one_in: u64) -> bool needs { NetCtrl, TapeCtrl }
layer std.sim.SimNet: std.sys.Net needs { NetCtrl, ClockCtrl, TapeCtrl }
fn std.sim.SimNet.pair() -> (std.os.Fd, std.os.Fd) needs { std.sys.Net } fails { std.sys.IoError }
fn std.sim.simpoll_has_rw(interest: std.sys.Interest) -> bool
fn std.sim.simpoll_drop_stale(mut p: std.sys.Poller, pid: Option<u64>, fd: i32) needs { NetCtrl } fails { std.sys.IoError }
layer std.sim.SimPoll: std.sys.Poll needs { NetCtrl, ClockCtrl }
layer std.sim.NetEnv = { SimClock, SimNet, SimPoll }
fn std.simd.i8x16.splat(x: i8) -> simd<i8, 16> = @intrinsic("simd_splat")
fn std.simd.i8x16.from_array(a: [i8; 16]) -> simd<i8, 16> = @intrinsic("simd_from_array")
fn std.simd.i8x16.to_array(v: simd<i8, 16>) -> [i8; 16] = @intrinsic("simd_to_array")
fn std.simd.i8x16.lane(v: simd<i8, 16>, i: u64) -> i8 = @intrinsic("simd_lane")
fn std.simd.i8x16.load(bytes: [u8], at: u64) -> simd<i8, 16> = @intrinsic("simd_load")
fn std.simd.i8x16.store(v: simd<i8, 16>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.i8x16.load_slice(xs: [i8], at: u64) -> simd<i8, 16> = @intrinsic("simd_load_slice")
fn std.simd.i8x16.store_slice(v: simd<i8, 16>, mut dst: [i8], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.i8x16.reduce_add(v: simd<i8, 16>) -> i8 = @intrinsic("simd_reduce_add")
fn std.simd.i8x16.sat_add(a: simd<i8, 16>, b: simd<i8, 16>) -> simd<i8, 16> = @intrinsic("simd_sat_add")
fn std.simd.i8x16.sat_sub(a: simd<i8, 16>, b: simd<i8, 16>) -> simd<i8, 16> = @intrinsic("simd_sat_sub")
fn std.simd.i8x16.select(m: simd<bool, 16>, t: simd<i8, 16>, f: simd<i8, 16>) -> simd<i8, 16> = @intrinsic("simd_select")
fn std.simd.i8x16.sdot(acc: simd<i32, 4>, a: simd<i8, 16>, b: simd<i8, 16>) -> simd<i32, 4> = @intrinsic("simd_sdot")
fn std.simd.i8x16.min(a: simd<i8, 16>, b: simd<i8, 16>) -> simd<i8, 16>
fn std.simd.i8x16.max(a: simd<i8, 16>, b: simd<i8, 16>) -> simd<i8, 16>
fn std.simd.i8x16.clamp(v: simd<i8, 16>, lo: i8, hi: i8) -> simd<i8, 16> requires lo <= hi
fn std.simd.i8x16.wrapping_add(a: simd<i8, 16>, b: simd<i8, 16>) -> simd<i8, 16>
fn std.simd.i8x16.wrapping_sub(a: simd<i8, 16>, b: simd<i8, 16>) -> simd<i8, 16>
fn std.simd.i8x32.splat(x: i8) -> simd<i8, 32> = @intrinsic("simd_splat")
fn std.simd.i8x32.from_array(a: [i8; 32]) -> simd<i8, 32> = @intrinsic("simd_from_array")
fn std.simd.i8x32.to_array(v: simd<i8, 32>) -> [i8; 32] = @intrinsic("simd_to_array")
fn std.simd.i8x32.lane(v: simd<i8, 32>, i: u64) -> i8 = @intrinsic("simd_lane")
fn std.simd.i8x32.load(bytes: [u8], at: u64) -> simd<i8, 32> = @intrinsic("simd_load")
fn std.simd.i8x32.store(v: simd<i8, 32>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.i8x32.load_slice(xs: [i8], at: u64) -> simd<i8, 32> = @intrinsic("simd_load_slice")
fn std.simd.i8x32.store_slice(v: simd<i8, 32>, mut dst: [i8], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.i8x32.popcount(v: simd<i8, 32>) -> simd<i8, 32> = @intrinsic("simd_popcount")
fn std.simd.i8x32.reduce_add(v: simd<i8, 32>) -> i8 = @intrinsic("simd_reduce_add")
fn std.simd.i8x32.sat_add(a: simd<i8, 32>, b: simd<i8, 32>) -> simd<i8, 32> = @intrinsic("simd_sat_add")
fn std.simd.i8x32.sat_sub(a: simd<i8, 32>, b: simd<i8, 32>) -> simd<i8, 32> = @intrinsic("simd_sat_sub")
fn std.simd.i8x32.select(m: simd<bool, 32>, t: simd<i8, 32>, f: simd<i8, 32>) -> simd<i8, 32> = @intrinsic("simd_select")
fn std.simd.i8x32.sdot(acc: simd<i32, 8>, a: simd<i8, 32>, b: simd<i8, 32>) -> simd<i32, 8>
fn std.simd.i8x32.min(a: simd<i8, 32>, b: simd<i8, 32>) -> simd<i8, 32>
fn std.simd.i8x32.max(a: simd<i8, 32>, b: simd<i8, 32>) -> simd<i8, 32>
fn std.simd.i8x32.reduce_min(v: simd<i8, 32>) -> i8
fn std.simd.i8x32.reduce_max(v: simd<i8, 32>) -> i8
fn std.simd.i8x32.clamp(v: simd<i8, 32>, lo: i8, hi: i8) -> simd<i8, 32> requires lo <= hi
fn std.simd.i8x32.wrapping_add(a: simd<i8, 32>, b: simd<i8, 32>) -> simd<i8, 32>
fn std.simd.i8x32.wrapping_sub(a: simd<i8, 32>, b: simd<i8, 32>) -> simd<i8, 32>
fn std.simd.i8x64.splat(x: i8) -> simd<i8, 64> = @intrinsic("simd_splat")
fn std.simd.i8x64.from_array(a: [i8; 64]) -> simd<i8, 64> = @intrinsic("simd_from_array")
fn std.simd.i8x64.to_array(v: simd<i8, 64>) -> [i8; 64] = @intrinsic("simd_to_array")
fn std.simd.i8x64.lane(v: simd<i8, 64>, i: u64) -> i8 = @intrinsic("simd_lane")
fn std.simd.i8x64.load(bytes: [u8], at: u64) -> simd<i8, 64> = @intrinsic("simd_load")
fn std.simd.i8x64.store(v: simd<i8, 64>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.i8x64.load_slice(xs: [i8], at: u64) -> simd<i8, 64> = @intrinsic("simd_load_slice")
fn std.simd.i8x64.store_slice(v: simd<i8, 64>, mut dst: [i8], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.i8x64.popcount(v: simd<i8, 64>) -> simd<i8, 64> = @intrinsic("simd_popcount")
fn std.simd.i8x64.reduce_add(v: simd<i8, 64>) -> i8 = @intrinsic("simd_reduce_add")
fn std.simd.i8x64.sat_add(a: simd<i8, 64>, b: simd<i8, 64>) -> simd<i8, 64> = @intrinsic("simd_sat_add")
fn std.simd.i8x64.sat_sub(a: simd<i8, 64>, b: simd<i8, 64>) -> simd<i8, 64> = @intrinsic("simd_sat_sub")
fn std.simd.i8x64.select(m: simd<bool, 64>, t: simd<i8, 64>, f: simd<i8, 64>) -> simd<i8, 64> = @intrinsic("simd_select")
fn std.simd.i8x64.min(a: simd<i8, 64>, b: simd<i8, 64>) -> simd<i8, 64>
fn std.simd.i8x64.max(a: simd<i8, 64>, b: simd<i8, 64>) -> simd<i8, 64>
fn std.simd.i8x64.reduce_min(v: simd<i8, 64>) -> i8
fn std.simd.i8x64.reduce_max(v: simd<i8, 64>) -> i8
fn std.simd.i8x64.clamp(v: simd<i8, 64>, lo: i8, hi: i8) -> simd<i8, 64> requires lo <= hi
fn std.simd.i8x64.wrapping_add(a: simd<i8, 64>, b: simd<i8, 64>) -> simd<i8, 64>
fn std.simd.i8x64.wrapping_sub(a: simd<i8, 64>, b: simd<i8, 64>) -> simd<i8, 64>
fn std.simd.u8x16.splat(x: u8) -> simd<u8, 16> = @intrinsic("simd_splat")
fn std.simd.u8x16.from_array(a: [u8; 16]) -> simd<u8, 16> = @intrinsic("simd_from_array")
fn std.simd.u8x16.to_array(v: simd<u8, 16>) -> [u8; 16] = @intrinsic("simd_to_array")
fn std.simd.u8x16.lane(v: simd<u8, 16>, i: u64) -> u8 = @intrinsic("simd_lane")
fn std.simd.u8x16.load(bytes: [u8], at: u64) -> simd<u8, 16> = @intrinsic("simd_load")
fn std.simd.u8x16.store(v: simd<u8, 16>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.u8x16.load_tail(bytes: [u8], at: u64, pad: u8) -> simd<u8, 16> requires at <= bytes.len
fn std.simd.u8x16.load_slice(bytes: [u8], at: u64) -> simd<u8, 16> = @intrinsic("simd_load_slice")
fn std.simd.u8x16.store_slice(v: simd<u8, 16>, mut dst: [u8], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.u8x16.alignr(prev: simd<u8, 16>, curr: simd<u8, 16>, k: u32) -> simd<u8, 16> = @intrinsic("simd_alignr")
fn std.simd.u8x16.popcount(v: simd<u8, 16>) -> simd<u8, 16> = @intrinsic("simd_popcount")
fn std.simd.u8x16.reduce_add(v: simd<u8, 16>) -> u8 = @intrinsic("simd_reduce_add")
fn std.simd.u8x16.swizzle(tbl: simd<u8, 16>, idx: simd<u8, 16>) -> simd<u8, 16> = @intrinsic("simd_swizzle")
fn std.simd.u8x16.sat_add(a: simd<u8, 16>, b: simd<u8, 16>) -> simd<u8, 16> = @intrinsic("simd_sat_add")
fn std.simd.u8x16.sat_sub(a: simd<u8, 16>, b: simd<u8, 16>) -> simd<u8, 16> = @intrinsic("simd_sat_sub")
fn std.simd.u8x16.select(m: simd<bool, 16>, t: simd<u8, 16>, f: simd<u8, 16>) -> simd<u8, 16> = @intrinsic("simd_select")
fn std.simd.u8x16.udot(acc: simd<u32, 4>, a: simd<u8, 16>, b: simd<u8, 16>) -> simd<u32, 4> = @intrinsic("simd_udot")
fn std.simd.u8x16.usdot(acc: simd<i32, 4>, a: simd<u8, 16>, b: simd<i8, 16>) -> simd<i32, 4> = @intrinsic("simd_usdot")
fn std.simd.u8x16.compress(v: simd<u8, 16>, mask: simd<bool, 16>) -> simd<u8, 16> = @intrinsic("simd_compress")
fn std.simd.u8x16.min(a: simd<u8, 16>, b: simd<u8, 16>) -> simd<u8, 16>
fn std.simd.u8x16.max(a: simd<u8, 16>, b: simd<u8, 16>) -> simd<u8, 16>
fn std.simd.u8x16.wrapping_add(a: simd<u8, 16>, b: simd<u8, 16>) -> simd<u8, 16>
fn std.simd.u8x16.wrapping_sub(a: simd<u8, 16>, b: simd<u8, 16>) -> simd<u8, 16>
fn std.simd.u8x16.in_range(v: simd<u8, 16>, lo: u8, hi: u8) -> simd<bool, 16> requires lo <= hi
fn std.simd.u8x16.to_ascii_lower(v: simd<u8, 16>) -> simd<u8, 16>
fn std.simd.u8x32.splat(x: u8) -> simd<u8, 32> = @intrinsic("simd_splat")
fn std.simd.u8x32.from_array(a: [u8; 32]) -> simd<u8, 32> = @intrinsic("simd_from_array")
fn std.simd.u8x32.to_array(v: simd<u8, 32>) -> [u8; 32] = @intrinsic("simd_to_array")
fn std.simd.u8x32.lane(v: simd<u8, 32>, i: u64) -> u8 = @intrinsic("simd_lane")
fn std.simd.u8x32.load(bytes: [u8], at: u64) -> simd<u8, 32> = @intrinsic("simd_load")
fn std.simd.u8x32.store(v: simd<u8, 32>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.u8x32.load_tail(bytes: [u8], at: u64, pad: u8) -> simd<u8, 32> requires at <= bytes.len
fn std.simd.u8x32.load_slice(bytes: [u8], at: u64) -> simd<u8, 32> = @intrinsic("simd_load_slice")
fn std.simd.u8x32.store_slice(v: simd<u8, 32>, mut dst: [u8], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.u8x32.alignr(prev: simd<u8, 32>, curr: simd<u8, 32>, k: u32) -> simd<u8, 32> = @intrinsic("simd_alignr")
fn std.simd.u8x32.popcount(v: simd<u8, 32>) -> simd<u8, 32> = @intrinsic("simd_popcount")
fn std.simd.u8x32.reduce_add(v: simd<u8, 32>) -> u8 = @intrinsic("simd_reduce_add")
fn std.simd.u8x32.swizzle(tbl: simd<u8, 32>, idx: simd<u8, 32>) -> simd<u8, 32> = @intrinsic("simd_swizzle")
fn std.simd.u8x32.sat_add(a: simd<u8, 32>, b: simd<u8, 32>) -> simd<u8, 32> = @intrinsic("simd_sat_add")
fn std.simd.u8x32.sat_sub(a: simd<u8, 32>, b: simd<u8, 32>) -> simd<u8, 32> = @intrinsic("simd_sat_sub")
fn std.simd.u8x32.select(m: simd<bool, 32>, t: simd<u8, 32>, f: simd<u8, 32>) -> simd<u8, 32> = @intrinsic("simd_select")
fn std.simd.u8x32.usdot(acc: simd<i32, 8>, a: simd<u8, 32>, b: simd<i8, 32>) -> simd<i32, 8> = @intrinsic("simd_usdot")
fn std.simd.u8x32.compress(v: simd<u8, 32>, mask: simd<bool, 32>) -> simd<u8, 32> = @intrinsic("simd_compress")
fn std.simd.u8x32.min(a: simd<u8, 32>, b: simd<u8, 32>) -> simd<u8, 32>
fn std.simd.u8x32.max(a: simd<u8, 32>, b: simd<u8, 32>) -> simd<u8, 32>
fn std.simd.u8x32.wrapping_add(a: simd<u8, 32>, b: simd<u8, 32>) -> simd<u8, 32>
fn std.simd.u8x32.wrapping_sub(a: simd<u8, 32>, b: simd<u8, 32>) -> simd<u8, 32>
fn std.simd.u8x32.in_range(v: simd<u8, 32>, lo: u8, hi: u8) -> simd<bool, 32> requires lo <= hi
fn std.simd.u8x32.to_ascii_lower(v: simd<u8, 32>) -> simd<u8, 32>
fn std.simd.u8x64.splat(x: u8) -> simd<u8, 64> = @intrinsic("simd_splat")
fn std.simd.u8x64.from_array(a: [u8; 64]) -> simd<u8, 64> = @intrinsic("simd_from_array")
fn std.simd.u8x64.to_array(v: simd<u8, 64>) -> [u8; 64] = @intrinsic("simd_to_array")
fn std.simd.u8x64.lane(v: simd<u8, 64>, i: u64) -> u8 = @intrinsic("simd_lane")
fn std.simd.u8x64.load(bytes: [u8], at: u64) -> simd<u8, 64> = @intrinsic("simd_load")
fn std.simd.u8x64.store(v: simd<u8, 64>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.u8x64.load_tail(bytes: [u8], at: u64, pad: u8) -> simd<u8, 64> requires at <= bytes.len
fn std.simd.u8x64.load_slice(bytes: [u8], at: u64) -> simd<u8, 64> = @intrinsic("simd_load_slice")
fn std.simd.u8x64.store_slice(v: simd<u8, 64>, mut dst: [u8], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.u8x64.alignr(prev: simd<u8, 64>, curr: simd<u8, 64>, k: u32) -> simd<u8, 64> = @intrinsic("simd_alignr")
fn std.simd.u8x64.popcount(v: simd<u8, 64>) -> simd<u8, 64> = @intrinsic("simd_popcount")
fn std.simd.u8x64.reduce_add(v: simd<u8, 64>) -> u8 = @intrinsic("simd_reduce_add")
fn std.simd.u8x64.swizzle(tbl: simd<u8, 64>, idx: simd<u8, 64>) -> simd<u8, 64> = @intrinsic("simd_swizzle")
fn std.simd.u8x64.sat_add(a: simd<u8, 64>, b: simd<u8, 64>) -> simd<u8, 64> = @intrinsic("simd_sat_add")
fn std.simd.u8x64.sat_sub(a: simd<u8, 64>, b: simd<u8, 64>) -> simd<u8, 64> = @intrinsic("simd_sat_sub")
fn std.simd.u8x64.select(m: simd<bool, 64>, t: simd<u8, 64>, f: simd<u8, 64>) -> simd<u8, 64> = @intrinsic("simd_select")
fn std.simd.u8x64.usdot(acc: simd<i32, 16>, a: simd<u8, 64>, b: simd<i8, 64>) -> simd<i32, 16> = @intrinsic("simd_usdot")
fn std.simd.u8x64.compress(v: simd<u8, 64>, mask: simd<bool, 64>) -> simd<u8, 64> = @intrinsic("simd_compress")
fn std.simd.u8x64.min(a: simd<u8, 64>, b: simd<u8, 64>) -> simd<u8, 64>
fn std.simd.u8x64.max(a: simd<u8, 64>, b: simd<u8, 64>) -> simd<u8, 64>
fn std.simd.u8x64.wrapping_add(a: simd<u8, 64>, b: simd<u8, 64>) -> simd<u8, 64>
fn std.simd.u8x64.wrapping_sub(a: simd<u8, 64>, b: simd<u8, 64>) -> simd<u8, 64>
fn std.simd.u8x64.in_range(v: simd<u8, 64>, lo: u8, hi: u8) -> simd<bool, 64> requires lo <= hi
fn std.simd.u8x64.to_ascii_lower(v: simd<u8, 64>) -> simd<u8, 64>
fn std.simd.boolx2.bitmask(m: simd<bool, 2>) -> u32 = @intrinsic("simd_movemask")
fn std.simd.boolx2.splat(x: bool) -> simd<bool, 2> = @intrinsic("simd_splat")
fn std.simd.boolx2.from_array(a: [bool; 2]) -> simd<bool, 2> = @intrinsic("simd_from_array")
fn std.simd.boolx2.to_array(m: simd<bool, 2>) -> [bool; 2] = @intrinsic("simd_to_array")
fn std.simd.boolx2.lane(m: simd<bool, 2>, i: u64) -> bool = @intrinsic("simd_lane")
fn std.simd.boolx2.any(m: simd<bool, 2>) -> bool
fn std.simd.boolx2.all(m: simd<bool, 2>) -> bool
fn std.simd.boolx4.bitmask(m: simd<bool, 4>) -> u32 = @intrinsic("simd_movemask")
fn std.simd.boolx4.splat(x: bool) -> simd<bool, 4> = @intrinsic("simd_splat")
fn std.simd.boolx4.from_array(a: [bool; 4]) -> simd<bool, 4> = @intrinsic("simd_from_array")
fn std.simd.boolx4.to_array(m: simd<bool, 4>) -> [bool; 4] = @intrinsic("simd_to_array")
fn std.simd.boolx4.lane(m: simd<bool, 4>, i: u64) -> bool = @intrinsic("simd_lane")
fn std.simd.boolx4.any(m: simd<bool, 4>) -> bool
fn std.simd.boolx4.all(m: simd<bool, 4>) -> bool
fn std.simd.boolx8.bitmask(m: simd<bool, 8>) -> u32 = @intrinsic("simd_movemask")
fn std.simd.boolx8.splat(x: bool) -> simd<bool, 8> = @intrinsic("simd_splat")
fn std.simd.boolx8.from_array(a: [bool; 8]) -> simd<bool, 8> = @intrinsic("simd_from_array")
fn std.simd.boolx8.to_array(m: simd<bool, 8>) -> [bool; 8] = @intrinsic("simd_to_array")
fn std.simd.boolx8.lane(m: simd<bool, 8>, i: u64) -> bool = @intrinsic("simd_lane")
fn std.simd.boolx8.any(m: simd<bool, 8>) -> bool
fn std.simd.boolx8.all(m: simd<bool, 8>) -> bool
fn std.simd.boolx16.bitmask(m: simd<bool, 16>) -> u32 = @intrinsic("simd_movemask")
fn std.simd.boolx16.splat(x: bool) -> simd<bool, 16> = @intrinsic("simd_splat")
fn std.simd.boolx16.from_array(a: [bool; 16]) -> simd<bool, 16> = @intrinsic("simd_from_array")
fn std.simd.boolx16.to_array(m: simd<bool, 16>) -> [bool; 16] = @intrinsic("simd_to_array")
fn std.simd.boolx16.lane(m: simd<bool, 16>, i: u64) -> bool = @intrinsic("simd_lane")
fn std.simd.boolx16.any(m: simd<bool, 16>) -> bool
fn std.simd.boolx16.all(m: simd<bool, 16>) -> bool
fn std.simd.boolx16.select_u8(m: simd<bool, 16>, t: u8, f: u8) -> simd<u8, 16>
fn std.simd.boolx32.bitmask(m: simd<bool, 32>) -> u32 = @intrinsic("simd_movemask")
fn std.simd.boolx32.splat(x: bool) -> simd<bool, 32> = @intrinsic("simd_splat")
fn std.simd.boolx32.from_array(a: [bool; 32]) -> simd<bool, 32> = @intrinsic("simd_from_array")
fn std.simd.boolx32.to_array(m: simd<bool, 32>) -> [bool; 32] = @intrinsic("simd_to_array")
fn std.simd.boolx32.lane(m: simd<bool, 32>, i: u64) -> bool = @intrinsic("simd_lane")
fn std.simd.boolx32.any(m: simd<bool, 32>) -> bool
fn std.simd.boolx32.all(m: simd<bool, 32>) -> bool
fn std.simd.boolx32.select_u8(m: simd<bool, 32>, t: u8, f: u8) -> simd<u8, 32>
fn std.simd.boolx64.bitmask(m: simd<bool, 64>) -> u64 = @intrinsic("simd_movemask")
fn std.simd.boolx64.splat(x: bool) -> simd<bool, 64> = @intrinsic("simd_splat")
fn std.simd.boolx64.from_array(a: [bool; 64]) -> simd<bool, 64> = @intrinsic("simd_from_array")
fn std.simd.boolx64.to_array(m: simd<bool, 64>) -> [bool; 64] = @intrinsic("simd_to_array")
fn std.simd.boolx64.lane(m: simd<bool, 64>, i: u64) -> bool = @intrinsic("simd_lane")
fn std.simd.boolx64.any(m: simd<bool, 64>) -> bool
fn std.simd.boolx64.all(m: simd<bool, 64>) -> bool
fn std.simd.boolx64.select_u8(m: simd<bool, 64>, t: u8, f: u8) -> simd<u8, 64>
fn std.simd.i16x8.splat(x: i16) -> simd<i16, 8> = @intrinsic("simd_splat")
fn std.simd.i16x8.from_array(a: [i16; 8]) -> simd<i16, 8> = @intrinsic("simd_from_array")
fn std.simd.i16x8.to_array(v: simd<i16, 8>) -> [i16; 8] = @intrinsic("simd_to_array")
fn std.simd.i16x8.lane(v: simd<i16, 8>, i: u64) -> i16 = @intrinsic("simd_lane")
fn std.simd.i16x8.load(bytes: [u8], at: u64) -> simd<i16, 8> = @intrinsic("simd_load")
fn std.simd.i16x8.store(v: simd<i16, 8>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.i16x8.load_slice(xs: [i16], at: u64) -> simd<i16, 8> = @intrinsic("simd_load_slice")
fn std.simd.i16x8.store_slice(v: simd<i16, 8>, mut dst: [i16], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.i16x8.reduce_add(v: simd<i16, 8>) -> i16 = @intrinsic("simd_reduce_add")
fn std.simd.i16x8.sat_add(a: simd<i16, 8>, b: simd<i16, 8>) -> simd<i16, 8> = @intrinsic("simd_sat_add")
fn std.simd.i16x8.sat_sub(a: simd<i16, 8>, b: simd<i16, 8>) -> simd<i16, 8> = @intrinsic("simd_sat_sub")
fn std.simd.i16x8.select(m: simd<bool, 8>, t: simd<i16, 8>, f: simd<i16, 8>) -> simd<i16, 8> = @intrinsic("simd_select")
fn std.simd.i16x8.min(a: simd<i16, 8>, b: simd<i16, 8>) -> simd<i16, 8>
fn std.simd.i16x8.max(a: simd<i16, 8>, b: simd<i16, 8>) -> simd<i16, 8>
fn std.simd.i16x8.wrapping_add(a: simd<i16, 8>, b: simd<i16, 8>) -> simd<i16, 8>
fn std.simd.i16x8.wrapping_sub(a: simd<i16, 8>, b: simd<i16, 8>) -> simd<i16, 8>
fn std.simd.i16x8.madd(a: simd<i16, 8>, b: simd<i16, 8>) -> simd<i32, 4> = @intrinsic("simd_madd")
fn std.simd.i16x16.splat(x: i16) -> simd<i16, 16> = @intrinsic("simd_splat")
fn std.simd.i16x16.from_array(a: [i16; 16]) -> simd<i16, 16> = @intrinsic("simd_from_array")
fn std.simd.i16x16.to_array(v: simd<i16, 16>) -> [i16; 16] = @intrinsic("simd_to_array")
fn std.simd.i16x16.lane(v: simd<i16, 16>, i: u64) -> i16 = @intrinsic("simd_lane")
fn std.simd.i16x16.load(bytes: [u8], at: u64) -> simd<i16, 16> = @intrinsic("simd_load")
fn std.simd.i16x16.store(v: simd<i16, 16>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.i16x16.load_slice(xs: [i16], at: u64) -> simd<i16, 16> = @intrinsic("simd_load_slice")
fn std.simd.i16x16.store_slice(v: simd<i16, 16>, mut dst: [i16], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.i16x16.reduce_add(v: simd<i16, 16>) -> i16 = @intrinsic("simd_reduce_add")
fn std.simd.i16x16.sat_add(a: simd<i16, 16>, b: simd<i16, 16>) -> simd<i16, 16> = @intrinsic("simd_sat_add")
fn std.simd.i16x16.sat_sub(a: simd<i16, 16>, b: simd<i16, 16>) -> simd<i16, 16> = @intrinsic("simd_sat_sub")
fn std.simd.i16x16.select(m: simd<bool, 16>, t: simd<i16, 16>, f: simd<i16, 16>) -> simd<i16, 16> = @intrinsic("simd_select")
fn std.simd.i16x16.min(a: simd<i16, 16>, b: simd<i16, 16>) -> simd<i16, 16>
fn std.simd.i16x16.max(a: simd<i16, 16>, b: simd<i16, 16>) -> simd<i16, 16>
fn std.simd.i16x16.wrapping_add(a: simd<i16, 16>, b: simd<i16, 16>) -> simd<i16, 16>
fn std.simd.i16x16.wrapping_sub(a: simd<i16, 16>, b: simd<i16, 16>) -> simd<i16, 16>
fn std.simd.i16x16.madd(a: simd<i16, 16>, b: simd<i16, 16>) -> simd<i32, 8> = @intrinsic("simd_madd")
fn std.simd.i16x16.widen_u8(v: simd<u8, 16>) -> simd<i16, 16> = @intrinsic("simd_widen_u8")
fn std.simd.i16x16.widen_i8(v: simd<i8, 16>) -> simd<i16, 16> = @intrinsic("simd_widen_i8")
fn std.simd.u16x16.splat(x: u16) -> simd<u16, 16> = @intrinsic("simd_splat")
fn std.simd.u16x16.from_array(a: [u16; 16]) -> simd<u16, 16> = @intrinsic("simd_from_array")
fn std.simd.u16x16.to_array(v: simd<u16, 16>) -> [u16; 16] = @intrinsic("simd_to_array")
fn std.simd.u16x16.lane(v: simd<u16, 16>, i: u64) -> u16 = @intrinsic("simd_lane")
fn std.simd.u16x16.load(bytes: [u8], at: u64) -> simd<u16, 16> = @intrinsic("simd_load")
fn std.simd.u16x16.load_slice(xs: [u16], at: u64) -> simd<u16, 16> = @intrinsic("simd_load_slice")
fn std.simd.u16x16.store(v: simd<u16, 16>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.u16x16.store_slice(v: simd<u16, 16>, mut dst: [u16], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.u16x16.popcount(v: simd<u16, 16>) -> simd<u16, 16> = @intrinsic("simd_popcount")
fn std.simd.u16x16.reduce_add(v: simd<u16, 16>) -> u16 = @intrinsic("simd_reduce_add")
fn std.simd.u16x16.sat_add(a: simd<u16, 16>, b: simd<u16, 16>) -> simd<u16, 16> = @intrinsic("simd_sat_add")
fn std.simd.u16x16.sat_sub(a: simd<u16, 16>, b: simd<u16, 16>) -> simd<u16, 16> = @intrinsic("simd_sat_sub")
fn std.simd.u16x16.select(m: simd<bool, 16>, t: simd<u16, 16>, f: simd<u16, 16>) -> simd<u16, 16> = @intrinsic("simd_select")
fn std.simd.u32x4.splat(x: u32) -> simd<u32, 4> = @intrinsic("simd_splat")
fn std.simd.u32x4.from_array(a: [u32; 4]) -> simd<u32, 4> = @intrinsic("simd_from_array")
fn std.simd.u32x4.to_array(v: simd<u32, 4>) -> [u32; 4] = @intrinsic("simd_to_array")
fn std.simd.u32x4.lane(v: simd<u32, 4>, i: u64) -> u32 = @intrinsic("simd_lane")
fn std.simd.u32x4.load(bytes: [u8], at: u64) -> simd<u32, 4> = @intrinsic("simd_load")
fn std.simd.u32x4.load_slice(xs: [u32], at: u64) -> simd<u32, 4> = @intrinsic("simd_load_slice")
fn std.simd.u32x4.store(v: simd<u32, 4>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.u32x4.store_slice(v: simd<u32, 4>, mut dst: [u32], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.u32x4.select(m: simd<bool, 4>, t: simd<u32, 4>, f: simd<u32, 4>) -> simd<u32, 4> = @intrinsic("simd_select")
fn std.simd.u32x4.popcount(v: simd<u32, 4>) -> simd<u32, 4> = @intrinsic("simd_popcount")
fn std.simd.u32x4.reduce_add(v: simd<u32, 4>) -> u32 = @intrinsic("simd_reduce_add")
fn std.simd.u32x4.rotate_right(v: simd<u32, 4>, n: u32) -> simd<u32, 4> = @intrinsic("rotate_right")
fn std.simd.u32x4.rotate_left(v: simd<u32, 4>, n: u32) -> simd<u32, 4> = @intrinsic("rotate_left")
fn std.simd.u32x4.sat_add(a: simd<u32, 4>, b: simd<u32, 4>) -> simd<u32, 4> = @intrinsic("simd_sat_add")
fn std.simd.u32x4.sat_sub(a: simd<u32, 4>, b: simd<u32, 4>) -> simd<u32, 4> = @intrinsic("simd_sat_sub")
fn std.simd.u32x4.min(a: simd<u32, 4>, b: simd<u32, 4>) -> simd<u32, 4>
fn std.simd.u32x4.max(a: simd<u32, 4>, b: simd<u32, 4>) -> simd<u32, 4>
fn std.simd.u32x4.reduce_min(v: simd<u32, 4>) -> u32
fn std.simd.u32x4.reduce_max(v: simd<u32, 4>) -> u32
fn std.simd.u32x4.clamp(v: simd<u32, 4>, lo: u32, hi: u32) -> simd<u32, 4> requires lo <= hi
fn std.simd.u32x4.wrapping_add(a: simd<u32, 4>, b: simd<u32, 4>) -> simd<u32, 4>
fn std.simd.u32x4.wrapping_sub(a: simd<u32, 4>, b: simd<u32, 4>) -> simd<u32, 4>
fn std.simd.u32x4.to_f32(v: simd<u32, 4>) -> simd<f32, 4>
fn std.simd.i32x4.load_slice(xs: [i32], at: u64) -> simd<i32, 4> = @intrinsic("simd_load_slice")
fn std.simd.i32x4.store_slice(v: simd<i32, 4>, mut dst: [i32], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.i32x4.splat(x: i32) -> simd<i32, 4> = @intrinsic("simd_splat")
fn std.simd.i32x4.from_array(a: [i32; 4]) -> simd<i32, 4> = @intrinsic("simd_from_array")
fn std.simd.i32x4.to_array(v: simd<i32, 4>) -> [i32; 4] = @intrinsic("simd_to_array")
fn std.simd.i32x4.lane(v: simd<i32, 4>, i: u64) -> i32 = @intrinsic("simd_lane")
fn std.simd.i32x4.load(bytes: [u8], at: u64) -> simd<i32, 4> = @intrinsic("simd_load")
fn std.simd.i32x4.store(v: simd<i32, 4>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.i32x4.reduce_add(v: simd<i32, 4>) -> i32 = @intrinsic("simd_reduce_add")
fn std.simd.i32x4.select(m: simd<bool, 4>, t: simd<i32, 4>, f: simd<i32, 4>) -> simd<i32, 4> = @intrinsic("simd_select")
fn std.simd.i32x4.min(a: simd<i32, 4>, b: simd<i32, 4>) -> simd<i32, 4>
fn std.simd.i32x4.max(a: simd<i32, 4>, b: simd<i32, 4>) -> simd<i32, 4>
fn std.simd.i32x4.clamp(v: simd<i32, 4>, lo: i32, hi: i32) -> simd<i32, 4> requires lo <= hi
fn std.simd.i32x4.wrapping_add(a: simd<i32, 4>, b: simd<i32, 4>) -> simd<i32, 4>
fn std.simd.i32x4.wrapping_sub(a: simd<i32, 4>, b: simd<i32, 4>) -> simd<i32, 4>
fn std.simd.i32x4.to_f32(v: simd<i32, 4>) -> simd<f32, 4>
fn std.simd.i32x8.splat(x: i32) -> simd<i32, 8> = @intrinsic("simd_splat")
fn std.simd.i32x8.from_array(a: [i32; 8]) -> simd<i32, 8> = @intrinsic("simd_from_array")
fn std.simd.i32x8.to_array(v: simd<i32, 8>) -> [i32; 8] = @intrinsic("simd_to_array")
fn std.simd.i32x8.lane(v: simd<i32, 8>, i: u64) -> i32 = @intrinsic("simd_lane")
fn std.simd.i32x8.load(bytes: [u8], at: u64) -> simd<i32, 8> = @intrinsic("simd_load")
fn std.simd.i32x8.store(v: simd<i32, 8>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.i32x8.load_slice(xs: [i32], at: u64) -> simd<i32, 8> = @intrinsic("simd_load_slice")
fn std.simd.i32x8.store_slice(v: simd<i32, 8>, mut dst: [i32], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.i32x8.reduce_add(v: simd<i32, 8>) -> i32 = @intrinsic("simd_reduce_add")
fn std.simd.i32x8.select(m: simd<bool, 8>, t: simd<i32, 8>, f: simd<i32, 8>) -> simd<i32, 8> = @intrinsic("simd_select")
fn std.simd.i32x8.min(a: simd<i32, 8>, b: simd<i32, 8>) -> simd<i32, 8>
fn std.simd.i32x8.max(a: simd<i32, 8>, b: simd<i32, 8>) -> simd<i32, 8>
fn std.simd.i32x8.clamp(v: simd<i32, 8>, lo: i32, hi: i32) -> simd<i32, 8> requires lo <= hi
fn std.simd.i32x8.wrapping_add(a: simd<i32, 8>, b: simd<i32, 8>) -> simd<i32, 8>
fn std.simd.i32x8.wrapping_sub(a: simd<i32, 8>, b: simd<i32, 8>) -> simd<i32, 8>
fn std.simd.i32x8.widen_i16(v: simd<i16, 8>) -> simd<i32, 8>
fn std.simd.i32x8.to_f32(v: simd<i32, 8>) -> simd<f32, 8>
fn std.simd.i32x16.splat(x: i32) -> simd<i32, 16> = @intrinsic("simd_splat")
fn std.simd.i32x16.from_array(a: [i32; 16]) -> simd<i32, 16> = @intrinsic("simd_from_array")
fn std.simd.i32x16.to_array(v: simd<i32, 16>) -> [i32; 16] = @intrinsic("simd_to_array")
fn std.simd.i32x16.lane(v: simd<i32, 16>, i: u64) -> i32 = @intrinsic("simd_lane")
fn std.simd.i32x16.load(bytes: [u8], at: u64) -> simd<i32, 16> = @intrinsic("simd_load")
fn std.simd.i32x16.store(v: simd<i32, 16>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.i32x16.load_slice(xs: [i32], at: u64) -> simd<i32, 16> = @intrinsic("simd_load_slice")
fn std.simd.i32x16.store_slice(v: simd<i32, 16>, mut dst: [i32], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.i32x16.reduce_add(v: simd<i32, 16>) -> i32 = @intrinsic("simd_reduce_add")
fn std.simd.i32x16.select(m: simd<bool, 16>, t: simd<i32, 16>, f: simd<i32, 16>) -> simd<i32, 16> = @intrinsic("simd_select")
fn std.simd.i32x16.min(a: simd<i32, 16>, b: simd<i32, 16>) -> simd<i32, 16>
fn std.simd.i32x16.max(a: simd<i32, 16>, b: simd<i32, 16>) -> simd<i32, 16>
fn std.simd.i32x16.clamp(v: simd<i32, 16>, lo: i32, hi: i32) -> simd<i32, 16> requires lo <= hi
fn std.simd.i32x16.wrapping_add(a: simd<i32, 16>, b: simd<i32, 16>) -> simd<i32, 16>
fn std.simd.i32x16.wrapping_sub(a: simd<i32, 16>, b: simd<i32, 16>) -> simd<i32, 16>
fn std.simd.u32x8.splat(x: u32) -> simd<u32, 8> = @intrinsic("simd_splat")
fn std.simd.u32x8.from_array(a: [u32; 8]) -> simd<u32, 8> = @intrinsic("simd_from_array")
fn std.simd.u32x8.to_array(v: simd<u32, 8>) -> [u32; 8] = @intrinsic("simd_to_array")
fn std.simd.u32x8.lane(v: simd<u32, 8>, i: u64) -> u32 = @intrinsic("simd_lane")
fn std.simd.u32x8.load(bytes: [u8], at: u64) -> simd<u32, 8> = @intrinsic("simd_load")
fn std.simd.u32x8.store(v: simd<u32, 8>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.u32x8.load_slice(xs: [u32], at: u64) -> simd<u32, 8> = @intrinsic("simd_load_slice")
fn std.simd.u32x8.store_slice(v: simd<u32, 8>, mut dst: [u32], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.u32x8.popcount(v: simd<u32, 8>) -> simd<u32, 8> = @intrinsic("simd_popcount")
fn std.simd.u32x8.reduce_add(v: simd<u32, 8>) -> u32 = @intrinsic("simd_reduce_add")
fn std.simd.u32x8.rotate_right(v: simd<u32, 8>, n: u32) -> simd<u32, 8> = @intrinsic("rotate_right")
fn std.simd.u32x8.rotate_left(v: simd<u32, 8>, n: u32) -> simd<u32, 8> = @intrinsic("rotate_left")
fn std.simd.u32x8.select(m: simd<bool, 8>, t: simd<u32, 8>, f: simd<u32, 8>) -> simd<u32, 8> = @intrinsic("simd_select")
fn std.simd.u32x8.sat_add(a: simd<u32, 8>, b: simd<u32, 8>) -> simd<u32, 8> = @intrinsic("simd_sat_add")
fn std.simd.u32x8.sat_sub(a: simd<u32, 8>, b: simd<u32, 8>) -> simd<u32, 8> = @intrinsic("simd_sat_sub")
fn std.simd.u32x8.min(a: simd<u32, 8>, b: simd<u32, 8>) -> simd<u32, 8>
fn std.simd.u32x8.max(a: simd<u32, 8>, b: simd<u32, 8>) -> simd<u32, 8>
fn std.simd.u32x8.reduce_min(v: simd<u32, 8>) -> u32
fn std.simd.u32x8.reduce_max(v: simd<u32, 8>) -> u32
fn std.simd.u32x8.clamp(v: simd<u32, 8>, lo: u32, hi: u32) -> simd<u32, 8> requires lo <= hi
fn std.simd.u32x8.wrapping_add(a: simd<u32, 8>, b: simd<u32, 8>) -> simd<u32, 8>
fn std.simd.u32x8.wrapping_sub(a: simd<u32, 8>, b: simd<u32, 8>) -> simd<u32, 8>
fn std.simd.u32x8.to_f32(v: simd<u32, 8>) -> simd<f32, 8>
fn std.simd.f32x4.from_array(a: [f32; 4]) -> simd<f32, 4> = @intrinsic("simd_from_array")
fn std.simd.f32x4.to_array(v: simd<f32, 4>) -> [f32; 4] = @intrinsic("simd_to_array")
fn std.simd.f32x4.splat(x: f32) -> simd<f32, 4> = @intrinsic("simd_splat")
fn std.simd.f32x4.lane(v: simd<f32, 4>, i: u64) -> f32 = @intrinsic("simd_lane")
fn std.simd.f32x4.load(bytes: [u8], at: u64) -> simd<f32, 4> = @intrinsic("simd_load")
fn std.simd.f32x4.load_slice(xs: [f32], at: u64) -> simd<f32, 4> = @intrinsic("simd_load_slice")
fn std.simd.f32x4.store(v: simd<f32, 4>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.f32x4.store_slice(v: simd<f32, 4>, mut dst: [f32], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.f32x4.select(m: simd<bool, 4>, t: simd<f32, 4>, f: simd<f32, 4>) -> simd<f32, 4> = @intrinsic("simd_select")
fn std.simd.f32x4.fma(a: simd<f32, 4>, b: simd<f32, 4>, c: simd<f32, 4>) -> simd<f32, 4> = @intrinsic("simd_fma")
fn std.simd.f32x4.reduce_add(v: simd<f32, 4>) -> f32 = @intrinsic("simd_reduce_add")
fn std.simd.f32x4.add(a: simd<f32, 4>, b: simd<f32, 4>) -> simd<f32, 4>
fn std.simd.f32x4.sub(a: simd<f32, 4>, b: simd<f32, 4>) -> simd<f32, 4>
fn std.simd.f32x4.mul(a: simd<f32, 4>, b: simd<f32, 4>) -> simd<f32, 4>
fn std.simd.f32x4.div(a: simd<f32, 4>, b: simd<f32, 4>) -> simd<f32, 4>
fn std.simd.f32x4.neg(v: simd<f32, 4>) -> simd<f32, 4>
fn std.simd.f32x4.abs(v: simd<f32, 4>) -> simd<f32, 4>
fn std.simd.f32x4.sqrt(v: simd<f32, 4>) -> simd<f32, 4>
fn std.simd.f32x4.min(a: simd<f32, 4>, b: simd<f32, 4>) -> simd<f32, 4>
fn std.simd.f32x4.max(a: simd<f32, 4>, b: simd<f32, 4>) -> simd<f32, 4>
fn std.simd.f32x4.reduce_min(v: simd<f32, 4>) -> f32
fn std.simd.f32x4.reduce_max(v: simd<f32, 4>) -> f32
fn std.simd.f32x4.clamp(v: simd<f32, 4>, lo: f32, hi: f32) -> simd<f32, 4> requires lo <= hi
fn std.simd.f32x4.to_f16(v: simd<f32, 4>) -> simd<f16, 4>
fn std.simd.f32x4.to_i32(v: simd<f32, 4>) -> simd<i32, 4>
fn std.simd.f32x4.to_u32(v: simd<f32, 4>) -> simd<u32, 4>
fn std.simd.f32x8.from_array(a: [f32; 8]) -> simd<f32, 8> = @intrinsic("simd_from_array")
fn std.simd.f32x8.to_array(v: simd<f32, 8>) -> [f32; 8] = @intrinsic("simd_to_array")
fn std.simd.f32x8.splat(x: f32) -> simd<f32, 8> = @intrinsic("simd_splat")
fn std.simd.f32x8.lane(v: simd<f32, 8>, i: u64) -> f32 = @intrinsic("simd_lane")
fn std.simd.f32x8.load(bytes: [u8], at: u64) -> simd<f32, 8> = @intrinsic("simd_load")
fn std.simd.f32x8.store(v: simd<f32, 8>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.f32x8.load_slice(xs: [f32], at: u64) -> simd<f32, 8> = @intrinsic("simd_load_slice")
fn std.simd.f32x8.store_slice(v: simd<f32, 8>, mut dst: [f32], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.f32x8.select(m: simd<bool, 8>, t: simd<f32, 8>, f: simd<f32, 8>) -> simd<f32, 8> = @intrinsic("simd_select")
fn std.simd.f32x8.fma(a: simd<f32, 8>, b: simd<f32, 8>, c: simd<f32, 8>) -> simd<f32, 8> = @intrinsic("simd_fma")
fn std.simd.f32x8.reduce_add(v: simd<f32, 8>) -> f32 = @intrinsic("simd_reduce_add")
fn std.simd.f32x8.add(a: simd<f32, 8>, b: simd<f32, 8>) -> simd<f32, 8>
fn std.simd.f32x8.sub(a: simd<f32, 8>, b: simd<f32, 8>) -> simd<f32, 8>
fn std.simd.f32x8.mul(a: simd<f32, 8>, b: simd<f32, 8>) -> simd<f32, 8>
fn std.simd.f32x8.div(a: simd<f32, 8>, b: simd<f32, 8>) -> simd<f32, 8>
fn std.simd.f32x8.neg(v: simd<f32, 8>) -> simd<f32, 8>
fn std.simd.f32x8.abs(v: simd<f32, 8>) -> simd<f32, 8>
fn std.simd.f32x8.sqrt(v: simd<f32, 8>) -> simd<f32, 8>
fn std.simd.f32x8.min(a: simd<f32, 8>, b: simd<f32, 8>) -> simd<f32, 8>
fn std.simd.f32x8.max(a: simd<f32, 8>, b: simd<f32, 8>) -> simd<f32, 8>
fn std.simd.f32x8.reduce_min(v: simd<f32, 8>) -> f32
fn std.simd.f32x8.reduce_max(v: simd<f32, 8>) -> f32
fn std.simd.f32x8.clamp(v: simd<f32, 8>, lo: f32, hi: f32) -> simd<f32, 8> requires lo <= hi
fn std.simd.f32x8.to_f16(v: simd<f32, 8>) -> simd<f16, 8>
fn std.simd.f32x8.to_i32(v: simd<f32, 8>) -> simd<i32, 8>
fn std.simd.f32x8.to_u32(v: simd<f32, 8>) -> simd<u32, 8>
fn std.simd.f32x2.from_array(a: [f32; 2]) -> simd<f32, 2> = @intrinsic("simd_from_array")
fn std.simd.f32x2.to_array(v: simd<f32, 2>) -> [f32; 2] = @intrinsic("simd_to_array")
fn std.simd.f32x2.splat(x: f32) -> simd<f32, 2> = @intrinsic("simd_splat")
fn std.simd.f32x2.lane(v: simd<f32, 2>, i: u64) -> f32 = @intrinsic("simd_lane")
fn std.simd.f32x2.load(bytes: [u8], at: u64) -> simd<f32, 2> = @intrinsic("simd_load")
fn std.simd.f32x2.load_slice(xs: [f32], at: u64) -> simd<f32, 2> = @intrinsic("simd_load_slice")
fn std.simd.f32x2.store(v: simd<f32, 2>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.f32x2.store_slice(v: simd<f32, 2>, mut dst: [f32], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.f32x2.select(m: simd<bool, 2>, t: simd<f32, 2>, f: simd<f32, 2>) -> simd<f32, 2> = @intrinsic("simd_select")
fn std.simd.f32x2.fma(a: simd<f32, 2>, b: simd<f32, 2>, c: simd<f32, 2>) -> simd<f32, 2> = @intrinsic("simd_fma")
fn std.simd.f32x2.reduce_add(v: simd<f32, 2>) -> f32 = @intrinsic("simd_reduce_add")
fn std.simd.f32x2.add(a: simd<f32, 2>, b: simd<f32, 2>) -> simd<f32, 2>
fn std.simd.f32x2.sub(a: simd<f32, 2>, b: simd<f32, 2>) -> simd<f32, 2>
fn std.simd.f32x2.mul(a: simd<f32, 2>, b: simd<f32, 2>) -> simd<f32, 2>
fn std.simd.f32x2.div(a: simd<f32, 2>, b: simd<f32, 2>) -> simd<f32, 2>
fn std.simd.f32x2.neg(v: simd<f32, 2>) -> simd<f32, 2>
fn std.simd.f32x2.abs(v: simd<f32, 2>) -> simd<f32, 2>
fn std.simd.f32x2.sqrt(v: simd<f32, 2>) -> simd<f32, 2>
fn std.simd.f32x2.min(a: simd<f32, 2>, b: simd<f32, 2>) -> simd<f32, 2>
fn std.simd.f32x2.max(a: simd<f32, 2>, b: simd<f32, 2>) -> simd<f32, 2>
fn std.simd.f32x2.reduce_min(v: simd<f32, 2>) -> f32
fn std.simd.f32x2.reduce_max(v: simd<f32, 2>) -> f32
fn std.simd.f32x2.clamp(v: simd<f32, 2>, lo: f32, hi: f32) -> simd<f32, 2> requires lo <= hi
fn std.simd.f32x2.to_f16(v: simd<f32, 2>) -> simd<f16, 2>
fn std.simd.f64x4.from_array(a: [f64; 4]) -> simd<f64, 4> = @intrinsic("simd_from_array")
fn std.simd.f64x4.to_array(v: simd<f64, 4>) -> [f64; 4] = @intrinsic("simd_to_array")
fn std.simd.f64x4.splat(x: f64) -> simd<f64, 4> = @intrinsic("simd_splat")
fn std.simd.f64x4.lane(v: simd<f64, 4>, i: u64) -> f64 = @intrinsic("simd_lane")
fn std.simd.f64x4.load(bytes: [u8], at: u64) -> simd<f64, 4> = @intrinsic("simd_load")
fn std.simd.f64x4.load_slice(xs: [f64], at: u64) -> simd<f64, 4> = @intrinsic("simd_load_slice")
fn std.simd.f64x4.store(v: simd<f64, 4>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.f64x4.store_slice(v: simd<f64, 4>, mut dst: [f64], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.f64x4.select(m: simd<bool, 4>, t: simd<f64, 4>, f: simd<f64, 4>) -> simd<f64, 4> = @intrinsic("simd_select")
fn std.simd.f64x4.fma(a: simd<f64, 4>, b: simd<f64, 4>, c: simd<f64, 4>) -> simd<f64, 4> = @intrinsic("simd_fma")
fn std.simd.f64x4.reduce_add(v: simd<f64, 4>) -> f64 = @intrinsic("simd_reduce_add")
fn std.simd.f64x4.add(a: simd<f64, 4>, b: simd<f64, 4>) -> simd<f64, 4>
fn std.simd.f64x4.sub(a: simd<f64, 4>, b: simd<f64, 4>) -> simd<f64, 4>
fn std.simd.f64x4.mul(a: simd<f64, 4>, b: simd<f64, 4>) -> simd<f64, 4>
fn std.simd.f64x4.div(a: simd<f64, 4>, b: simd<f64, 4>) -> simd<f64, 4>
fn std.simd.f64x4.neg(v: simd<f64, 4>) -> simd<f64, 4>
fn std.simd.f64x4.sqrt(v: simd<f64, 4>) -> simd<f64, 4>
fn std.simd.f64x4.abs(v: simd<f64, 4>) -> simd<f64, 4>
fn std.simd.f64x4.min(a: simd<f64, 4>, b: simd<f64, 4>) -> simd<f64, 4>
fn std.simd.f64x4.max(a: simd<f64, 4>, b: simd<f64, 4>) -> simd<f64, 4>
fn std.simd.f64x4.reduce_min(v: simd<f64, 4>) -> f64
fn std.simd.f64x4.reduce_max(v: simd<f64, 4>) -> f64
fn std.simd.f64x4.clamp(v: simd<f64, 4>, lo: f64, hi: f64) -> simd<f64, 4> requires lo <= hi
fn std.simd.f64x2.from_array(a: [f64; 2]) -> simd<f64, 2> = @intrinsic("simd_from_array")
fn std.simd.f64x2.to_array(v: simd<f64, 2>) -> [f64; 2] = @intrinsic("simd_to_array")
fn std.simd.f64x2.splat(x: f64) -> simd<f64, 2> = @intrinsic("simd_splat")
fn std.simd.f64x2.lane(v: simd<f64, 2>, i: u64) -> f64 = @intrinsic("simd_lane")
fn std.simd.f64x2.load(bytes: [u8], at: u64) -> simd<f64, 2> = @intrinsic("simd_load")
fn std.simd.f64x2.load_slice(xs: [f64], at: u64) -> simd<f64, 2> = @intrinsic("simd_load_slice")
fn std.simd.f64x2.store(v: simd<f64, 2>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.f64x2.store_slice(v: simd<f64, 2>, mut dst: [f64], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.f64x2.select(m: simd<bool, 2>, t: simd<f64, 2>, f: simd<f64, 2>) -> simd<f64, 2> = @intrinsic("simd_select")
fn std.simd.f64x2.fma(a: simd<f64, 2>, b: simd<f64, 2>, c: simd<f64, 2>) -> simd<f64, 2> = @intrinsic("simd_fma")
fn std.simd.f64x2.reduce_add(v: simd<f64, 2>) -> f64 = @intrinsic("simd_reduce_add")
fn std.simd.f64x2.add(a: simd<f64, 2>, b: simd<f64, 2>) -> simd<f64, 2>
fn std.simd.f64x2.sub(a: simd<f64, 2>, b: simd<f64, 2>) -> simd<f64, 2>
fn std.simd.f64x2.mul(a: simd<f64, 2>, b: simd<f64, 2>) -> simd<f64, 2>
fn std.simd.f64x2.div(a: simd<f64, 2>, b: simd<f64, 2>) -> simd<f64, 2>
fn std.simd.f64x2.neg(v: simd<f64, 2>) -> simd<f64, 2>
fn std.simd.f64x2.abs(v: simd<f64, 2>) -> simd<f64, 2>
fn std.simd.f64x2.sqrt(v: simd<f64, 2>) -> simd<f64, 2>
fn std.simd.f64x2.min(a: simd<f64, 2>, b: simd<f64, 2>) -> simd<f64, 2>
fn std.simd.f64x2.max(a: simd<f64, 2>, b: simd<f64, 2>) -> simd<f64, 2>
fn std.simd.f64x2.reduce_min(v: simd<f64, 2>) -> f64
fn std.simd.f64x2.reduce_max(v: simd<f64, 2>) -> f64
fn std.simd.f64x2.clamp(v: simd<f64, 2>, lo: f64, hi: f64) -> simd<f64, 2> requires lo <= hi
fn std.simd.f16x4.from_array(a: [f16; 4]) -> simd<f16, 4> = @intrinsic("simd_from_array")
fn std.simd.f16x4.to_array(v: simd<f16, 4>) -> [f16; 4] = @intrinsic("simd_to_array")
fn std.simd.f16x4.splat(x: f16) -> simd<f16, 4> = @intrinsic("simd_splat")
fn std.simd.f16x4.lane(v: simd<f16, 4>, i: u64) -> f16 = @intrinsic("simd_lane")
fn std.simd.f16x4.load(bytes: [u8], at: u64) -> simd<f16, 4> = @intrinsic("simd_load")
fn std.simd.f16x4.load_slice(xs: [f16], at: u64) -> simd<f16, 4> = @intrinsic("simd_load_slice")
fn std.simd.f16x4.store(v: simd<f16, 4>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.f16x4.store_slice(v: simd<f16, 4>, mut dst: [f16], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.f16x4.select(m: simd<bool, 4>, t: simd<f16, 4>, f: simd<f16, 4>) -> simd<f16, 4> = @intrinsic("simd_select")
fn std.simd.f16x4.fma(a: simd<f16, 4>, b: simd<f16, 4>, c: simd<f16, 4>) -> simd<f16, 4> = @intrinsic("simd_fma")
fn std.simd.f16x4.reduce_add(v: simd<f16, 4>) -> f16 = @intrinsic("simd_reduce_add")
fn std.simd.f16x4.add(a: simd<f16, 4>, b: simd<f16, 4>) -> simd<f16, 4>
fn std.simd.f16x4.sub(a: simd<f16, 4>, b: simd<f16, 4>) -> simd<f16, 4>
fn std.simd.f16x4.mul(a: simd<f16, 4>, b: simd<f16, 4>) -> simd<f16, 4>
fn std.simd.f16x4.div(a: simd<f16, 4>, b: simd<f16, 4>) -> simd<f16, 4>
fn std.simd.f16x4.neg(v: simd<f16, 4>) -> simd<f16, 4>
fn std.simd.f16x4.abs(v: simd<f16, 4>) -> simd<f16, 4>
fn std.simd.f16x4.sqrt(v: simd<f16, 4>) -> simd<f16, 4>
fn std.simd.f16x4.min(a: simd<f16, 4>, b: simd<f16, 4>) -> simd<f16, 4>
fn std.simd.f16x4.max(a: simd<f16, 4>, b: simd<f16, 4>) -> simd<f16, 4>
fn std.simd.f16x4.reduce_min(v: simd<f16, 4>) -> f16
fn std.simd.f16x4.reduce_max(v: simd<f16, 4>) -> f16
fn std.simd.f16x4.clamp(v: simd<f16, 4>, lo: f16, hi: f16) -> simd<f16, 4> requires lo <= hi
fn std.simd.f16x4.to_f32(v: simd<f16, 4>) -> simd<f32, 4>
fn std.simd.f16x8.from_array(a: [f16; 8]) -> simd<f16, 8> = @intrinsic("simd_from_array")
fn std.simd.f16x8.to_array(v: simd<f16, 8>) -> [f16; 8] = @intrinsic("simd_to_array")
fn std.simd.f16x8.splat(x: f16) -> simd<f16, 8> = @intrinsic("simd_splat")
fn std.simd.f16x8.lane(v: simd<f16, 8>, i: u64) -> f16 = @intrinsic("simd_lane")
fn std.simd.f16x8.load(bytes: [u8], at: u64) -> simd<f16, 8> = @intrinsic("simd_load")
fn std.simd.f16x8.load_slice(xs: [f16], at: u64) -> simd<f16, 8> = @intrinsic("simd_load_slice")
fn std.simd.f16x8.store(v: simd<f16, 8>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.f16x8.store_slice(v: simd<f16, 8>, mut dst: [f16], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.f16x8.select(m: simd<bool, 8>, t: simd<f16, 8>, f: simd<f16, 8>) -> simd<f16, 8> = @intrinsic("simd_select")
fn std.simd.f16x8.fma(a: simd<f16, 8>, b: simd<f16, 8>, c: simd<f16, 8>) -> simd<f16, 8> = @intrinsic("simd_fma")
fn std.simd.f16x8.reduce_add(v: simd<f16, 8>) -> f16 = @intrinsic("simd_reduce_add")
fn std.simd.f16x8.add(a: simd<f16, 8>, b: simd<f16, 8>) -> simd<f16, 8>
fn std.simd.f16x8.sub(a: simd<f16, 8>, b: simd<f16, 8>) -> simd<f16, 8>
fn std.simd.f16x8.mul(a: simd<f16, 8>, b: simd<f16, 8>) -> simd<f16, 8>
fn std.simd.f16x8.div(a: simd<f16, 8>, b: simd<f16, 8>) -> simd<f16, 8>
fn std.simd.f16x8.neg(v: simd<f16, 8>) -> simd<f16, 8>
fn std.simd.f16x8.abs(v: simd<f16, 8>) -> simd<f16, 8>
fn std.simd.f16x8.sqrt(v: simd<f16, 8>) -> simd<f16, 8>
fn std.simd.f16x8.min(a: simd<f16, 8>, b: simd<f16, 8>) -> simd<f16, 8>
fn std.simd.f16x8.max(a: simd<f16, 8>, b: simd<f16, 8>) -> simd<f16, 8>
fn std.simd.f16x8.reduce_min(v: simd<f16, 8>) -> f16
fn std.simd.f16x8.reduce_max(v: simd<f16, 8>) -> f16
fn std.simd.f16x8.clamp(v: simd<f16, 8>, lo: f16, hi: f16) -> simd<f16, 8> requires lo <= hi
fn std.simd.f16x8.to_f32(v: simd<f16, 8>) -> simd<f32, 8>
fn std.simd.f16x2.from_array(a: [f16; 2]) -> simd<f16, 2> = @intrinsic("simd_from_array")
fn std.simd.f16x2.to_array(v: simd<f16, 2>) -> [f16; 2] = @intrinsic("simd_to_array")
fn std.simd.f16x2.splat(x: f16) -> simd<f16, 2> = @intrinsic("simd_splat")
fn std.simd.f16x2.lane(v: simd<f16, 2>, i: u64) -> f16 = @intrinsic("simd_lane")
fn std.simd.f16x2.load(bytes: [u8], at: u64) -> simd<f16, 2> = @intrinsic("simd_load")
fn std.simd.f16x2.load_slice(xs: [f16], at: u64) -> simd<f16, 2> = @intrinsic("simd_load_slice")
fn std.simd.f16x2.store(v: simd<f16, 2>, mut dst: [u8], at: u64) = @intrinsic("simd_store")
fn std.simd.f16x2.store_slice(v: simd<f16, 2>, mut dst: [f16], at: u64) = @intrinsic("simd_store_slice")
fn std.simd.f16x2.select(m: simd<bool, 2>, t: simd<f16, 2>, f: simd<f16, 2>) -> simd<f16, 2> = @intrinsic("simd_select")
fn std.simd.f16x2.fma(a: simd<f16, 2>, b: simd<f16, 2>, c: simd<f16, 2>) -> simd<f16, 2> = @intrinsic("simd_fma")
fn std.simd.f16x2.reduce_add(v: simd<f16, 2>) -> f16 = @intrinsic("simd_reduce_add")
fn std.simd.f16x2.add(a: simd<f16, 2>, b: simd<f16, 2>) -> simd<f16, 2>
fn std.simd.f16x2.sub(a: simd<f16, 2>, b: simd<f16, 2>) -> simd<f16, 2>
fn std.simd.f16x2.mul(a: simd<f16, 2>, b: simd<f16, 2>) -> simd<f16, 2>
fn std.simd.f16x2.div(a: simd<f16, 2>, b: simd<f16, 2>) -> simd<f16, 2>
fn std.simd.f16x2.neg(v: simd<f16, 2>) -> simd<f16, 2>
fn std.simd.f16x2.abs(v: simd<f16, 2>) -> simd<f16, 2>
fn std.simd.f16x2.sqrt(v: simd<f16, 2>) -> simd<f16, 2>
fn std.simd.f16x2.min(a: simd<f16, 2>, b: simd<f16, 2>) -> simd<f16, 2>
fn std.simd.f16x2.max(a: simd<f16, 2>, b: simd<f16, 2>) -> simd<f16, 2>
fn std.simd.f16x2.reduce_min(v: simd<f16, 2>) -> f16
fn std.simd.f16x2.reduce_max(v: simd<f16, 2>) -> f16
fn std.simd.f16x2.clamp(v: simd<f16, 2>, lo: f16, hi: f16) -> simd<f16, 2> requires lo <= hi
fn std.simd.f16x2.to_f32(v: simd<f16, 2>) -> simd<f32, 2>
fn std.slice.new<T>(len: u64, init: T) -> [T] needs { std.mem.Arena } = @intrinsic("region_slice_new")
fn std.slice.len<T: ?Discard>(xs: [T]) -> u64 = @intrinsic("slice_len")
fn std.slice.is_empty<T: ?Discard>(xs: [T]) -> bool
fn std.slice.swap<T: ?Discard>(mut xs: [T], i: u64, j: u64)
fn std.slice.fill<T: std.Clone>(mut xs: [T], x: T)
fn std.slice.copy_from<T: std.Copy>(mut dst: [T], src: [T]) -> u64
fn std.slice.copy_within<T: std.Copy>(mut xs: [T], at: u64, from: u64, count: u64) requires at <= xs.len && count <= xs.len - at && from <= xs.len && count <= xs.len - from
fn std.slice.copy_bytes(mut dst: [u8], src: [u8]) -> u64
impl<T: std.Ord> std.SortOrder<T> for std.UseOrd<T>
impl<T> std.SortOrder<T> for std.UseClosure<T>
fn std.slice.sort<T: std.Ord>(mut xs: [T])
fn std.slice.sort_by<T>(mut xs: [T], cmp: (T, T) -> Ordering fails E) fails E
fn std.slice.sort_indexed_by<T>(mut xs: [T], cmp: (T, T) -> Ordering fails E) fails E
fn std.slice.sort_unstable<T: std.Ord>(mut xs: [T])
fn std.slice.sort_unstable_by<T>(mut xs: [T], cmp: (T, T) -> Ordering fails E) fails E
fn std.slice.rotate<T: ?Discard>(mut xs: [T], a: u64, m: u64, b: u64)
fn std.slice.eq<T: std.Eq + ?Discard>(a: [T], b: [T]) -> bool
fn std.slice.cmp<T: std.Ord + ?Discard>(a: [T], b: [T]) -> Ordering
fn std.slice.hash<T: std.Hash + ?Discard>(xs: [T]) -> u64
impl<T: std.Hash + ?Discard> std.Hash for [T]
fn std.slice.to_vec<T: std.Clone>(xs: [T]) -> Vec<T>
fn std.slice.for_each<T: ?Discard>(s: [T], f: T -> ())
fn std.slice.find_index<T: ?Discard>(s: [T], pred: T -> bool) -> Option<u64>
fn std.slice.any<T: ?Discard>(s: [T], pred: T -> bool) -> bool
fn std.slice.all<T: ?Discard>(s: [T], pred: T -> bool) -> bool
fn std.slice.binary_search_by<T: ?Discard>(xs: [T], cmp: T -> Ordering fails E) -> u64 fails { NotFound, E }
fn std.slice.partition_point<T: ?Discard>(xs: [T], pred: T -> bool fails E) -> u64 fails E
fn std.slice.chunks_mut_each<T>(mut items: [T], chunk_len: u64, f: (u64, mut [T]) -> () from {})
impl std.RadixWord for u64
impl std.RadixWord for i64
impl std.RadixWord for u32
impl std.RadixWord for i32
impl std.RadixWord for f64
impl std.RadixWord for f32
impl<T: RadixWord> std.RadixKey<T> for std.UseRadix<T>
impl<T: RadixWord> std.RadixKey<T> for std.UseStableRadix<T>
fn std.slice.sort_u64(mut xs: [u64])
fn std.slice.sort_i64(mut xs: [i64])
fn std.slice.sort_u32(mut xs: [u32])
fn std.slice.sort_i32(mut xs: [i32])
fn std.slice.sort_f64(mut xs: [f64])
fn std.slice.sort_f32(mut xs: [f32])
fn std.slice.sort_u64_stable(mut xs: [u64])
fn std.slice.sort_i64_stable(mut xs: [i64])
fn std.slice.sort_u32_stable(mut xs: [u32])
fn std.slice.sort_i32_stable(mut xs: [i32])
fn std.slice.sort_f64_stable(mut xs: [f64])
fn std.slice.sort_f32_stable(mut xs: [f32])
struct std.SlotMap.Key<T> { .. }
impl<T: ?Discard> std.Eq for SlotMap.Key<T>
impl<T: ?Discard> std.Hash for SlotMap.Key<T>
impl<T: ?Discard> std.Show for SlotMap.Key<T>
fn std.SlotMap.Key.raw<T: ?Discard>(k: SlotMap.Key<T>) -> u64
fn std.SlotMap.Key.from_raw<T: ?Discard>(raw: u64) -> Option<SlotMap.Key<T>>
struct std.SlotMap<T> { .. }
fn std.SlotMap.new<T: ?Discard>() -> SlotMap<T>
fn std.SlotMap.with_capacity<T: ?Discard>(cap: u64) -> SlotMap<T>
fn std.SlotMap.len<T: ?Discard>(m: SlotMap<T>) -> u64
fn std.SlotMap.is_empty<T: ?Discard>(m: SlotMap<T>) -> bool
fn std.SlotMap.insert<T: ?Discard>(mut m: SlotMap<T>, move value: T) -> SlotMap.Key<T>
fn std.SlotMap.index_of<T: ?Discard>(m: SlotMap<T>, key: SlotMap.Key<T>) -> Option<u64>
fn std.SlotMap.contains<T: ?Discard>(m: SlotMap<T>, key: SlotMap.Key<T>) -> bool
fn std.SlotMap.get_view<T: ?Discard>(m: SlotMap<T>, key: SlotMap.Key<T>) -> Option<view T>
fn std.SlotMap.update<T: ?Discard>(mut m: SlotMap<T>, key: SlotMap.Key<T>, f: (mut T) -> () fails E) fails { NotFound, E }
fn std.SlotMap.remove<T: ?Discard>(mut m: SlotMap<T>, key: SlotMap.Key<T>) -> Option<T>
fn std.SlotMap.values_view<T: ?Discard>(m: SlotMap<T>) -> [T]
fn std.SlotMap.values_mut<T>(mut m: SlotMap<T>) -> [T]
fn std.SlotMap.keys_view<T: ?Discard>(m: SlotMap<T>) -> [SlotMap.Key<T>]
fn std.SlotMap.retain<T>(mut m: SlotMap<T>, keep: T -> bool fails E) fails E
fn std.SlotMap.clear<T>(mut m: SlotMap<T>)
fn std.SlotMap.into_values<T: ?Discard>(move m: SlotMap<T>) -> Vec<T>
trait std.SoA
fn std.derive_soa(s: std.meta.Schema) -> std.meta.DerivePlan
impl<K: std.Eq> std.Eq for std.KeyIdx32<K>
impl<K: std.Ord> std.Ord for std.KeyIdx32<K>
impl<K: std.Eq> std.Eq for std.KeyIdx64<K>
impl<K: std.Ord> std.Ord for std.KeyIdx64<K>
fn std.sort.sort_by_key<T, K: std.Ord>(mut xs: [T], key: T -> K from { key } fails E) fails E
fn std.slice.sort_by_key<T, K: std.Ord>(mut xs: [T], key: T -> K from { key } fails E) fails E
fn std.Vec.sort_by_key<T, K: std.Ord>(mut v: Vec<T>, key: T -> K from { key } fails E) fails E
enum std.sync.Ordering { Relaxed, Acquire, Release, AcqRel, SeqCst }
struct std.sync.Atomic<T> { .. }
fn std.sync.Atomic.new<T: std.Copy>(move v: T) -> Atomic<T>
fn std.sync.Atomic.into_inner<T: std.Copy>(move a: Atomic<T>) -> T = @intrinsic("atomic_into_inner")
fn std.sync.Atomic.load<T: std.Copy>(a: Atomic<T>, order: Ordering) -> T = @intrinsic("atomic_load")
fn std.sync.Atomic.store<T: std.Copy>(a: Atomic<T>, val: T, order: Ordering) = @intrinsic("atomic_store")
fn std.sync.Atomic.swap<T: std.Copy>(a: Atomic<T>, val: T, order: Ordering) -> T = @intrinsic("atomic_swap")
fn std.sync.Atomic.compare_exchange<T: std.Copy>(a: Atomic<T>, expected: T, desired: T, ok: Ordering, fail_order: Ordering) -> (T, bool) = @intrinsic("atomic_compare_exchange")
fn std.sync.Atomic.fetch_add<T: std.Copy>(a: Atomic<T>, val: T, order: Ordering) -> T = @intrinsic("atomic_fetch_add")
fn std.sync.Atomic.fetch_sub<T: std.Copy>(a: Atomic<T>, val: T, order: Ordering) -> T = @intrinsic("atomic_fetch_sub")
fn std.sync.Atomic.fetch_and<T: std.Copy>(a: Atomic<T>, val: T, order: Ordering) -> T = @intrinsic("atomic_fetch_and")
fn std.sync.Atomic.fetch_or<T: std.Copy>(a: Atomic<T>, val: T, order: Ordering) -> T = @intrinsic("atomic_fetch_or")
fn std.sync.fence(order: Ordering) = @intrinsic("atomic_fence")
fn std.sync.next_unique_id() -> u64
fn std.sync.latch_process_seed(initial: u64) -> u64
fn std.Vec.zeroed_atomic_u32(n: u64) -> Vec<std.sync.Atomic<u32>>
fn std.Vec.zeroed_atomic_u64(n: u64) -> Vec<std.sync.Atomic<u64>>
struct std.sync.Barrier { .. }
fn std.sync.Barrier.new(parties: u64) -> Barrier requires parties > 0u64
fn std.sync.Barrier.parties(b: Barrier) -> u64
fn std.sync.Barrier.wait(b: Barrier) -> bool
const std.sync.CACHE_LINE_BYTES: u64 = 128u64
struct std.sync.CachePadded<T> { value: T }
fn std.sync.CachePadded.new<T: ?Discard>(move value: T) -> CachePadded<T>
fn std.sync.CachePadded.into_inner<T: ?Discard>(move p: CachePadded<T>) -> T
struct std.cell.Cell<T> { .. }
fn std.cell.Cell.new<T: std.Copy + std.Storable>(move value: T) -> Cell<T>
fn std.cell.Cell.get<T: std.Copy + std.Storable>(c: Cell<T>) -> T
fn std.cell.Cell.set<T: std.Copy + std.Storable>(c: Cell<T>, move value: T)
fn std.cell.Cell.replace<T: std.Copy + std.Storable>(c: Cell<T>, move value: T) -> T
fn std.cell.Cell.into_inner<T: std.Copy + std.Storable>(move c: Cell<T>) -> T = @intrinsic("atomic_into_inner")
enum std.sync.SendError<T> { Full { item: T }, Closed { item: T } }
enum std.sync.TryRecvError { Empty, Closed }
enum std.sync.RecvTimeoutError { Timeout, Closed }
struct std.sync.ChannelClosed {}
struct std.sync.SinkRaw { priv chan_a: u64 }
linear struct std.sync.Channel<T> { .. }
linear struct std.sync.Sink<T> { .. }
linear struct std.sync.Receiver<T> { .. }
fn std.sync.Channel.new<T: ?Discard + std.Portable>(cap: u64) -> Channel<T>
fn std.sync.Channel.unbounded<T: ?Discard + std.Portable>() -> Channel<T>
fn std.sync.Channel.sink<T: ?Discard + std.Portable>(ch: Channel<T>) -> Sink<T>
fn std.sync.Sink.share<T: ?Discard + std.Portable>(s: Sink<T>) -> Sink<T>
fn std.sync.Sink.release<T: ?Discard + std.Portable>(move s: Sink<T>)
fn std.sync.Sink.try_send<T: ?Discard + std.Portable>(s: Sink<T>, move item: T) -> std.Result<(), SendError<T>>
fn std.sync.Sink.send<T: ?Discard + std.Portable>(s: Sink<T>, move item: T) -> std.Result<(), SendError<T>>
fn std.sync.Sink.close<T: ?Discard + std.Portable>(s: Sink<T>)
fn std.sync.Channel.try_send<T: ?Discard + std.Portable>(ch: Channel<T>, move item: T) -> std.Result<(), SendError<T>>
fn std.sync.Channel.send<T: ?Discard + std.Portable>(ch: Channel<T>, move item: T) -> std.Result<(), SendError<T>>
fn std.sync.Channel.close<T: ?Discard + std.Portable>(ch: Channel<T>)
fn std.sync.Channel.try_recv<T: ?Discard + std.Portable>(ch: Channel<T>) -> std.Result<T, TryRecvError>
fn std.sync.Channel.recv<T: ?Discard + std.Portable>(ch: Channel<T>) -> T fails { ChannelClosed }
fn std.sync.Channel.recv_timeout<T: ?Discard + std.Portable>(ch: Channel<T>, timeout_ns: u64) -> std.Result<T, RecvTimeoutError>
fn std.sync.Channel.drain<T: ?Discard + std.Portable>(ch: Channel<T>, mut out: std.Vec<T>) -> u64
fn std.sync.Channel.len<T: ?Discard + std.Portable>(ch: Channel<T>) -> u64
fn std.sync.Channel.is_closed<T: ?Discard + std.Portable>(ch: Channel<T>) -> bool
fn std.sync.Channel.wake_count<T: ?Discard + std.Portable>(ch: Channel<T>) -> u32
fn std.sync.Channel.with_receiver<T: ?Discard + std.Portable, R: ?Discard>(ch: Channel<T>, body: Receiver<T> -> R from { body }) -> R
fn std.sync.Receiver.share<T: ?Discard + std.Portable>(r: Receiver<T>) -> Receiver<T>
fn std.sync.Receiver.release<T: ?Discard + std.Portable>(move r: Receiver<T>)
fn std.sync.Receiver.try_recv<T: ?Discard + std.Portable>(r: Receiver<T>) -> std.Result<T, TryRecvError>
fn std.sync.Receiver.recv<T: ?Discard + std.Portable>(r: Receiver<T>) -> T fails { ChannelClosed }
fn std.sync.Receiver.recv_timeout<T: ?Discard + std.Portable>(r: Receiver<T>, timeout_ns: u64) -> std.Result<T, RecvTimeoutError>
fn std.sync.Receiver.len<T: ?Discard + std.Portable>(r: Receiver<T>) -> u64
fn std.sync.Receiver.is_closed<T: ?Discard + std.Portable>(r: Receiver<T>) -> bool
fn std.sync.Channel.into_vec<T: ?Discard + std.Portable>(move ch: Channel<T>) -> std.Vec<T>
fn std.sync.Channel.close_drain<T: ?Discard + std.Portable>(move ch: Channel<T>, drop_item: (move T) -> () from { drop_item })
fn std.sync.Channel.release<T: std.Portable>(move ch: Channel<T>)
impl std.Hash for std.sync.FlightName
struct std.sync.SingleFlight<K, V, E> { .. }
fn std.sync.SingleFlight.new<K: std.Eq + std.Hash + std.Portable + std.Shareable, V: std.Portable + std.Shareable, E: std.Portable + std.Shareable>() -> SingleFlight<K, V, E>
fn std.sync.SingleFlight.share<K, V, E>(sf: SingleFlight<K, V, E>) -> SingleFlight<K, V, E>
fn std.sync.SingleFlight.release<K, V, E>(move sf: SingleFlight<K, V, E>)
fn std.sync.SingleFlight.in_flight<K, V, E>(sf: SingleFlight<K, V, E>) -> u64
fn std.sync.SingleFlight.forget<K: std.Eq + std.Hash + std.Portable + std.Shareable, V: std.Portable + std.Shareable, E: std.Portable + std.Shareable>(sf: SingleFlight<K, V, E>, key: K) -> bool
fn std.sync.SingleFlight.run_shared<K: std.Eq + std.Hash + std.Portable + std.Shareable, V: std.Portable + std.Shareable, E: std.Portable + std.Shareable>(sf: SingleFlight<K, V, E>, move key: K, work: () -> Result<V, E>,) -> Result<Shared<V>, Shared<E>> fails { std.tasks.Cancelled }
fn std.sync.SingleFlight.run_cloned<K: std.Eq + std.Hash + std.Portable + std.Shareable, V: std.Clone + std.Portable + std.Shareable, E: std.Clone + std.Portable + std.Shareable>(sf: SingleFlight<K, V, E>, move key: K, work: () -> Result<V, E>,) -> Result<V, E> fails { std.tasks.Cancelled }
linear struct std.sync.IoSlot { .. }
linear struct std.sync.ChanSource<T> { .. }
struct std.sync.InboxSignal { .. }
fn std.sync.IoSlot.new() -> IoSlot
fn std.sync.IoSlot.len(s: IoSlot) -> u64
fn std.sync.IoSlot.contains(s: IoSlot, src: WaitSource) -> bool
fn std.sync.IoSlot.io(mut s: IoSlot, fd: std.os.BorrowedFd, interest: std.sys.Interest) -> WaitSource needs { std.sys.Poll } fails { std.sys.IoError }
fn std.sync.IoSlot.timer(mut s: IoSlot, at_ns: u64) -> WaitSource
fn std.sync.IoSlot.set_timer(mut s: IoSlot, src: WaitSource, at_ns: u64) -> bool
fn std.sync.IoSlot.inbox(mut s: IoSlot) -> WaitSource
fn std.sync.IoSlot.inbox_signal(s: IoSlot, src: WaitSource) -> Option<InboxSignal>
fn std.sync.InboxSignal.signal(sig: InboxSignal) -> bool
fn std.sync.InboxSignal.share(sig: InboxSignal) -> InboxSignal
fn std.sync.InboxSignal.is_closed(sig: InboxSignal) -> bool
fn std.sync.InboxSignal.release(move sig: InboxSignal)
fn std.sync.IoSlot.chan<T: ?Discard + std.Portable>(mut s: IoSlot, rx: Receiver<T>) -> ChanSource<T>
fn std.sync.ChanSource.source<T: ?Discard + std.Portable>(c: ChanSource<T>) -> WaitSource
fn std.sync.IoSlot.chan_recv<T: ?Discard + std.Portable>(mut s: IoSlot, c: ChanSource<T>) -> Result<T, TryRecvError>
fn std.sync.IoSlot.remove_chan<T: ?Discard + std.Portable>(mut s: IoSlot, move c: ChanSource<T>) -> Option<T>
fn std.sync.IoSlot.remove(mut s: IoSlot, src: WaitSource) -> bool needs { std.sys.Poll } fails { std.sys.IoError }
fn std.sync.IoSlot.close(move s: IoSlot) needs { std.sys.Poll } fails { std.sys.IoError }
fn std.sync.IoSlot.unbind(mut s: IoSlot)
fn std.sync.IoSlot.is_bound(s: IoSlot) -> bool
fn std.sync.IoSlot.turn(mut s: IoSlot, mut out: Vec<WaitSource>) -> u64 needs { std.sys.Poll } fails { std.sys.IoError }
struct std.sync.Latch { .. }
fn std.sync.Latch.new(count: u64) -> Latch
fn std.sync.Latch.count(l: Latch) -> u64
fn std.sync.Latch.try_wait(l: Latch) -> bool
fn std.sync.Latch.count_down(l: Latch)
fn std.sync.Latch.count_down_by(l: Latch, n: u64)
fn std.sync.Latch.wait(l: Latch)
fn std.sync.Latch.wait_timeout(l: Latch, timeout: std.time.Duration) -> bool
fn std.sync.Latch.arrive_and_wait(l: Latch)
const std.sync.MUTEX_UNLOCKED: u32 = 0u32
const std.sync.MUTEX_LOCKED: u32 = 1u32
const std.sync.MUTEX_LOCKED_CONTENDED: u32 = 2u32
const std.sync.MUTEX_POISONED: u32 = 3u32
const std.sync.TLS_HELD_MUTEX: u64 = 56u64
const std.sync.TLS_EXPORT_DEPTH: u64 = 64u64
const std.sync.MUTEX_NODE_PREV: u64 = 0u64
const std.sync.MUTEX_NODE_STATE: u64 = 8u64
const std.sync.MUTEX_NODE_OWNER: u64 = 16u64
const std.sync.MUTEX_NODE_DEPTH: u64 = 24u64
const std.sync.MUTEX_NODE_WAKE_A: u64 = 32u64
const std.sync.MUTEX_NODE_WAKE_B: u64 = 40u64
const std.sync.MUTEX_NODE_BYTES: u64 = 48u64
linear struct std.sync.Mutex<T> { .. }
fn std.sync.Mutex.new<T: ?Discard + std.Portable>(move value: T) -> Mutex<T>
fn std.sync.Mutex.into_inner<T: ?Discard + std.Portable>(move m: Mutex<T>) -> T
fn std.sync.Mutex.is_locked<T: ?Discard + std.Portable>(m: Mutex<T>) -> bool
fn std.sync.Mutex.is_poisoned<T: ?Discard + std.Portable>(m: Mutex<T>) -> bool
fn std.sync.Mutex.is_held_by_current_task<T: ?Discard + std.Portable>(m: Mutex<T>) -> bool
fn std.sync.Mutex.with<T: ?Discard + std.Portable, R: ?Discard>(m: view Mutex<T>, body: (mut T) -> R from { body } fails E) -> R fails E
fn std.sync.Mutex.try_with<T: ?Discard + std.Portable, R: ?Discard>(m: view Mutex<T>, body: (mut T) -> R from { body } fails E) -> Option<R> fails E
struct std.Pinned {}
struct std.sync.Semaphore { .. }
fn std.sync.Semaphore.new(permits: u64) -> Semaphore
fn std.sync.Semaphore.available_permits(s: Semaphore) -> u64
fn std.sync.Semaphore.try_acquire(s: Semaphore, n: u64) -> bool
fn std.sync.Semaphore.try_acquire_one(s: Semaphore) -> bool
fn std.sync.Semaphore.acquire(s: Semaphore, n: u64)
fn std.sync.Semaphore.acquire_timeout(s: Semaphore, n: u64, timeout: std.time.Duration) -> bool
fn std.sync.Semaphore.release(s: Semaphore, n: u64)
fn std.sync.Semaphore.with_permit<R: ?Discard>(s: view Semaphore, n: u64, body: () -> R from { body } fails E) -> R fails E
fn std.sync.Semaphore.try_with_permit<R: ?Discard>(s: view Semaphore, n: u64, body: () -> R from { body } fails E) -> Option<R> fails E
linear struct std.sync.Shared<T> { .. }
fn std.sync.Shared.new<T: ?Discard + std.Portable + std.Shareable>(move value: T) -> Shared<T>
fn std.sync.Shared.share<T: ?Discard + std.Portable + std.Shareable>(s: Shared<T>) -> Shared<T>
fn std.sync.Shared.strong_count<T: ?Discard + std.Portable + std.Shareable>(s: Shared<T>) -> u64
fn std.sync.Shared.with<T: ?Discard + std.Portable + std.Shareable, R: ?Discard>(s: Shared<T>, f: T -> R from { f }) -> R
fn std.sync.Shared.try_unwrap<T: ?Discard + std.Portable + std.Shareable>(move s: Shared<T>) -> Result<T, Shared<T>>
fn std.sync.Shared.release<T: std.Portable + std.Shareable>(move s: Shared<T>)
fn std.sync.Shared.release_with<T: ?Discard + std.Portable + std.Shareable>(move s: Shared<T>, drop_value: (move T) -> () from { drop_value })
fn std.sync.Shared.new_mutex<T: ?Discard + std.Portable>(move value: T) -> Shared<Mutex<T>>
fn std.sync.Shared.with_mutex<T: ?Discard + std.Portable, R: ?Discard>(s: view Shared<Mutex<T>>, f: (mut T) -> R from { f } fails E) -> R fails E
fn std.sync.Shared.try_with_mutex<T: ?Discard + std.Portable, R: ?Discard>(s: view Shared<Mutex<T>>, f: (mut T) -> R from { f } fails E) -> Option<R> fails E
fn std.sync.Shared.try_unwrap_mutex<T: ?Discard + std.Portable>(move s: Shared<Mutex<T>>) -> Result<T, Shared<Mutex<T>>>
fn std.sync.Shared.release_mutex<T: std.Portable>(move s: Shared<Mutex<T>>)
fn std.sync.Shared.release_mutex_with<T: ?Discard + std.Portable>(move s: Shared<Mutex<T>>, drop_value: (move T) -> () from { drop_value })
fn std.sync.Shared.new_atomic<T: std.Copy + std.Portable + std.Shareable>(init: T) -> Shared<Atomic<T>>
fn std.sync.Shared.try_unwrap_atomic<T: std.Copy + std.Portable + std.Shareable>(move s: Shared<Atomic<T>>) -> Result<T, Shared<Atomic<T>>>
fn std.sync.Shared.release_atomic<T: std.Copy + std.Portable + std.Shareable>(move s: Shared<Atomic<T>>)
enum std.sync.WaitKind { Io, Timer, Inbox, Chan }
struct std.sync.WaitSource { .. }
fn std.sync.WaitSource.none() -> WaitSource
fn std.sync.WaitSource.is_valid(src: WaitSource) -> bool
fn std.sync.WaitSource.kind(src: WaitSource) -> WaitKind
fn std.sync.wait_clock_ns() -> u64
fn std.sync.wait_any(mut s: IoSlot, sources: [WaitSource], deadline_ns: Option<u64>) -> Option<u32> needs { std.sys.Poll } fails { std.sys.IoError, std.tasks.Cancelled }
struct std.sync.WaitFlag { .. }
fn std.sync.WaitFlag.new() -> WaitFlag
fn std.sync.WaitFlag.close(move f: WaitFlag)
fn std.sync.WaitFlag.notify_all(f: WaitFlag)
fn std.sync.WaitFlag.is_set(f: WaitFlag) -> bool
fn std.sync.WaitFlag.wait_timeout(f: WaitFlag, timeout_ns: u64) -> bool
fn std.sync.WaitFlag.wait_cancel(f: WaitFlag, timeout_ns: Option<u64>) -> bool
shareable service std.sys.Clock default std.sys.Clock.Live
fn std.sys.Clock.now() -> u64
fn std.sys.Clock.wall() -> std.time.Timestamp
fn std.sys.Clock.zone_offset(t: std.time.Timestamp) -> i64 fails { std.sys.IoError }
fn std.sys.Clock.sleep(d: std.time.Duration)
struct std.sys.CTm { words: [i64; 7] }
shareable extern service std.sys.SleepSys
fn std.sys.SleepSys.usleep(us: i32) -> i32 = "usleep"
fn std.sys.sleep_step_us(ns: u64, elapsed: u64) -> i32
layer std.sys.Clock.Live: std.sys.Clock
enum std.sys.IoKind { NotFound, Denied, Exists, NotDir, IsDir, Invalid, Other { code: i32 }, NotEmpty, TimedOut, BrokenPipe, UnexpectedEof, WouldBlock, NotPermitted }
fn std.sys.IoKind.message(kind: std.sys.IoKind) -> str
impl std.Show for std.sys.IoKind
struct std.sys.IoError { kind: std.sys.IoKind, path: str }
impl std.Show for std.sys.IoError
enum std.sys.StdinMode { Inherit, Null, Pipe }
enum std.sys.Stream { Capture, Null, File { path: str, append: bool = false }, Inherit, MergeStdout }
struct std.sys.SpawnOptions { stdin: std.sys.StdinMode, stdout: std.sys.Stream, stderr: std.sys.Stream, own_group: bool, reset_sigpipe: bool, detached: bool = false }
struct std.sys.Command { program: str, args: std.Vec<str>, cwd: str, env: std.Option<std.Vec<str>> = std.Option.None, stdout: std.sys.Stream, stderr: std.sys.Stream, timeout_ns: u64, raw_win_args: std.Option<str> = std.Option.None }
fn std.sys.command(program: str) -> std.sys.Command
fn std.sys.arg(mut cmd: std.sys.Command, a: str)
fn std.sys.Command.win_shell(comspec: str, raw: str) -> std.sys.Command
fn std.sys.in_dir(mut cmd: std.sys.Command, cwd: str)
struct std.sys.RawCommand { argv: std.Vec<std.bytes.Bytes>, cwd: str, env: std.Option<std.sys.EnvMap> = std.Option.None, raw_win_args: std.Option<str> = std.Option.None }
fn std.sys.RawCommand.new(move argv: std.Vec<std.bytes.Bytes>) -> std.sys.RawCommand
fn std.sys.RawCommand.in_dir(mut cmd: std.sys.RawCommand, cwd: str)
fn std.sys.timeout(mut cmd: std.sys.Command, ns: u64)
enum std.sys.Exit { Code { code: u8 }, Signal { number: u8 }, Unknown }
impl std.Show for std.sys.Exit
struct std.sys.Output { status: std.sys.Exit, stdout: str, stderr: str, timed_out: bool = false, elapsed_ms: u64 = 0 }
struct std.sys.Nonzero { output: std.sys.Output }
fn std.sys.io(kind: std.sys.IoKind, path: str) -> std.sys.IoError
fn std.sys.io_of(code: i32, path: str) -> std.sys.IoError
struct std.sys.NativeSpawnToken { priv _: std.Pinned, .. }
shareable service std.sys.Process default std.sys.SystemProcess
fn std.sys.Process.run_status(cmd: std.sys.Command) -> std.sys.Output from {} fails { std.sys.IoError }
fn std.sys.Process.self_path() -> str fails { std.sys.IoError }
fn std.sys.Process.pid() -> u32
fn std.sys.Process.kill(pid: u64, sig: i32) fails { std.os.Errno }
fn std.sys.Process.ignore_sigpipe()
fn std.sys.Process.exit(code: u8)
fn std.sys.allows_native_spawn() -> bool needs { std.sys.Process }
enum std.sys.FileAdvice { Normal, Random, Sequential, WillNeed, DontNeed }
fn std.sys.advise_file(fd: std.os.BorrowedFd, offset: u64, len: u64, advice: std.sys.FileAdvice) needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.set_file_nocache(fd: std.os.BorrowedFd, enabled: bool) needs { std.sys.Fs } fails { std.sys.IoError }
enum std.sys.CapState { Yes, No, Denied }
enum std.sys.Cap { IoUring, IoUringDeferTaskrun, IoUringNoSqarray, MembarrierPrivateExpedited, Epoll, Kqueue, Iocp, OsSyncWait, WaitOnAddress }
fn std.sys.Cap.name(c: std.sys.Cap) -> str
fn std.sys.Cap.fallback(c: std.sys.Cap) -> str
fn std.sys.cap_all() -> [std.sys.Cap; 9]
struct std.sys.CapSnapshot { .. }
fn std.sys.CapSnapshot.all_no() -> std.sys.CapSnapshot
fn std.sys.CapSnapshot.all_denied() -> std.sys.CapSnapshot
fn std.sys.CapSnapshot.get(s: std.sys.CapSnapshot, c: std.sys.Cap) -> std.sys.CapState
fn std.sys.CapSnapshot.set(mut s: std.sys.CapSnapshot, c: std.sys.Cap, st: std.sys.CapState)
fn std.sys.CapSnapshot.format(s: std.sys.CapSnapshot) -> str
service std.sys.Caps default std.sys.Caps.Live
fn std.sys.Caps.query(cap: std.sys.Cap) -> std.sys.CapState
layer std.sys.Caps.Live: std.sys.Caps needs { std.os.Libc }
layer std.sys.Caps.Empty: std.sys.Caps
layer std.sys.Caps.Denied: std.sys.Caps
fn std.sys.caps_snapshot() -> std.sys.CapSnapshot needs { std.sys.Caps }
enum std.sys.ColorMode { Never, Always, Auto }
fn std.sys.ColorMode.parse(text: str) -> std.sys.ColorMode fails { std.Malformed }
fn std.sys.ColorMode.is_enabled(c: std.sys.ColorMode, fd: i32) -> bool needs { std.sys.Env, std.sys.Stdio, std.os.Libc }
const std.sys.DNS_MAX_HOST_LEN: u64 = 253
const std.sys.SOCKADDR_IN_LEN: u32 = 16
const std.sys.SOCKADDR_IN6_LEN: u32 = 28
const std.sys.SIN_ADDR_OFF: u64 = 4
const std.sys.SIN6_ADDR_OFF: u64 = 8
const std.sys.EAI_BADFLAGS: i32 = dns_eai_for_os(std.os.target()).badflags
const std.sys.EAI_NONAME: i32 = dns_eai_for_os(std.os.target()).noname
const std.sys.EAI_AGAIN: i32 = dns_eai_for_os(std.os.target()).again
const std.sys.EAI_FAIL: i32 = dns_eai_for_os(std.os.target()).fail_code
const std.sys.EAI_NODATA: i32 = dns_eai_for_os(std.os.target()).nodata
const std.sys.EAI_FAMILY: i32 = dns_eai_for_os(std.os.target()).family
const std.sys.EAI_SOCKTYPE: i32 = dns_eai_for_os(std.os.target()).socktype
const std.sys.EAI_SERVICE: i32 = dns_eai_for_os(std.os.target()).service
const std.sys.EAI_MEMORY: i32 = dns_eai_for_os(std.os.target()).memory
const std.sys.EAI_SYSTEM: i32 = dns_eai_for_os(std.os.target()).system
const std.sys.EAI_OVERFLOW: i32 = dns_eai_for_os(std.os.target()).overflow
enum std.sys.DnsError { InvalidHost { host: str }, NotFound { host: str }, TemporaryFailure { host: str }, ServerFailure { host: str }, OutOfMemory { host: str }, Platform { host: str, code: i32 } }
struct std.sys.CAddrInfo { flags: i32, family: i32, socktype: i32, protocol: i32, addrlen: u32, pad: u32, ptr_24: u64, ptr_32: u64, next: u64 }
struct std.sys.AddrInfoLayout { size: u64, flags_off: u64, family_off: u64, socktype_off: u64, protocol_off: u64, addrlen_off: u64, addr_off: u64, canonname_off: u64, next_off: u64 }
fn std.sys.addrinfo_layout_for_os(os: std.os.Os) -> std.sys.AddrInfoLayout
fn std.sys.addrinfo_layout() -> std.sys.AddrInfoLayout
fn std.sys.dns_validate_host(host: str) fails { std.sys.DnsError }
fn std.sys.dns_error_of_for_os(os: std.os.Os, host: str, code: i32) -> std.sys.DnsError
fn std.sys.dns_error_of(host: str, code: i32) -> std.sys.DnsError
fn std.sys.format_ipv4(octets: [u8; 4]) -> str
fn std.sys.format_ipv6(bytes: [u8; 16]) -> str
shareable service std.sys.Dns default std.sys.Dns.Live
fn std.sys.Dns.resolve(host: str) -> Vec<str> fails { std.sys.DnsError }
layer std.sys.Dns.Live: std.sys.Dns
struct std.sys.DnsRecords { entries: Map<str, Vec<str>>, errors: Map<str, std.sys.DnsError> }
shareable service std.sys.DnsTable
fn std.sys.DnsTable.lookup(host: str) -> Vec<str> fails { std.sys.DnsError }
fn std.sys.DnsTable.set(host: str, addrs: Vec<str>)
fn std.sys.DnsTable.set_error(host: str, err: std.sys.DnsError)
fn std.sys.DnsTable.remove(host: str)
fn std.sys.DnsTable.clear()
layer std.sys.Dns.Memory: std.sys.Dns, std.sys.DnsTable
enum std.sys.EnvCase { Exact, AsciiFold }
fn std.sys.EnvCase.host() -> std.sys.EnvCase
struct std.sys.EnvEntryBytes { key: std.bytes.Bytes, value: std.bytes.Bytes }
impl std.Eq for std.sys.EnvEntryBytes
struct std.sys.EnvMap { .. }
impl std.Eq for std.EnvPatchOp
struct std.sys.EnvPatch { .. }
enum std.sys.ChildEnv { Inherit, InheritWith { patch: std.sys.EnvPatch }, Exact { env: std.sys.EnvMap } }
fn std.sys.ChildEnv.clear() -> std.sys.ChildEnv
fn std.sys.EnvMap.empty() -> std.sys.EnvMap
fn std.sys.EnvMap.empty_in(case_mode: std.sys.EnvCase) -> std.sys.EnvMap
fn std.sys.EnvMap.from(pairs: [(str, str)]) -> std.sys.EnvMap fails { std.Malformed }
fn std.sys.EnvMap.from_in(case_mode: std.sys.EnvCase, pairs: [(str, str)],) -> std.sys.EnvMap fails { std.Malformed }
fn std.sys.EnvMap.from_entries_in(case_mode: std.sys.EnvCase, move entries: Vec<std.sys.EnvEntryBytes>,) -> std.sys.EnvMap fails { std.Malformed }
fn std.sys.EnvMap.case_mode(m: std.sys.EnvMap) -> std.sys.EnvCase
fn std.sys.EnvMap.len(m: std.sys.EnvMap) -> u64
fn std.sys.EnvMap.is_empty(m: std.sys.EnvMap) -> bool
fn std.sys.EnvMap.get(m: std.sys.EnvMap, name: str) -> Option<str>
fn std.sys.EnvMap.get_bytes(m: std.sys.EnvMap, name: str) -> Option<std.bytes.Bytes>
fn std.sys.EnvMap.entries_bytes(m: std.sys.EnvMap) -> Vec<std.sys.EnvEntryBytes>
fn std.sys.EnvMap.set(move m: std.sys.EnvMap, key: str, value: str,) -> std.sys.EnvMap fails { std.Malformed }
fn std.sys.EnvMap.set_bytes(move m: std.sys.EnvMap, key: [u8], value: [u8],) -> std.sys.EnvMap fails { std.Malformed }
fn std.sys.EnvMap.unset(move m: std.sys.EnvMap, key: str) -> std.sys.EnvMap
fn std.sys.EnvMap.apply(move m: std.sys.EnvMap, patch: std.sys.EnvPatch) -> std.sys.EnvMap
fn std.sys.EnvPatch.new() -> std.sys.EnvPatch
fn std.sys.EnvPatch.len(p: std.sys.EnvPatch) -> u64
fn std.sys.EnvPatch.is_empty(p: std.sys.EnvPatch) -> bool
fn std.sys.EnvPatch.set(move p: std.sys.EnvPatch, key: str, value: str,) -> std.sys.EnvPatch fails { std.Malformed }
fn std.sys.EnvPatch.set_bytes(move p: std.sys.EnvPatch, key: [u8], value: [u8],) -> std.sys.EnvPatch fails { std.Malformed }
fn std.sys.EnvPatch.unset(move p: std.sys.EnvPatch, key: str) -> std.sys.EnvPatch
fn std.sys.EnvPatch.unset_all(move p: std.sys.EnvPatch, keys: [str]) -> std.sys.EnvPatch
fn std.sys.Env.var_non_empty(name: str) -> std.Option<str> needs { std.sys.Env }
fn std.sys.Env.var_strict(name: str) -> std.Option<str> needs { std.sys.Env } fails { std.Malformed }
fn std.sys.Env.vars() -> Vec<(str, str)> needs { std.sys.Env }
fn std.sys.Env.snapshot() -> std.sys.EnvMap needs { std.sys.Env }
layer std.sys.Env.Fixed(move map: std.sys.EnvMap): std.sys.Env
layer std.sys.Env.Empty: std.sys.Env
layer std.sys.Env.Overlay(move patch: std.sys.EnvPatch): std.sys.Env needs { std.sys.Env }
enum std.sys.FileKind { File, Dir, Symlink, Other }
impl std.Show for std.sys.FileKind
struct std.sys.FileId { dev: u64, low: u64, high: u64 = 0 }
struct std.sys.Stat { kind: std.sys.FileKind, len: u64, modified: std.time.Timestamp, inode: u64, inode_hi: u64 = 0, mode: u16 = 0u16, dev: u64 = 0u64, changed: std.time.Timestamp = std.time.Timestamp { ns: 0 }, nlink: u64 = 0 }
fn std.sys.Stat.file_id(st: std.sys.Stat) -> Option<std.sys.FileId>
struct std.sys.DirEntry { name: str, kind: std.sys.FileKind, hidden: bool = false }
enum std.sys.FileTime { Omit, Now, At { value: std.time.Timestamp } }
struct std.sys.NativeFileFd { .. }
struct std.sys.NativeWatchToken { priv _: std.Pinned, .. }
fn std.sys.allows_native_watch() -> bool needs { std.sys.Fs }
shareable service std.sys.Fs default std.sys.SystemFs
fn std.sys.Fs.read(path: str) -> std.Vec<u8> fails { std.sys.IoError }
fn std.sys.Fs.read_into(path: str, mut into: std.bytes.Bytes) fails { std.sys.IoError }
fn std.sys.Fs.read_text(path: str) -> str fails { std.sys.IoError, std.Malformed }
fn std.sys.Fs.write(path: str, bytes: std.Vec<u8>) fails { std.sys.IoError }
fn std.sys.Fs.list(dir: str) -> std.Vec<std.sys.DirEntry> fails { std.sys.IoError }
fn std.sys.Fs.list_lossless(dir: str) -> std.os.DirListing fails { std.sys.IoError }
fn std.sys.Fs.stat(path: str) -> std.sys.Stat fails { std.sys.IoError }
fn std.sys.Fs.stat_fd(fd: std.os.Fd) -> std.sys.Stat fails { std.sys.IoError }
fn std.sys.Fs.remove(path: str) fails { std.sys.IoError }
fn std.sys.Fs.rename(from: str, to: str) fails { std.sys.IoError }
fn std.sys.Fs.create_dir_mode(path: str, mode: u32) fails { std.sys.IoError }
fn std.sys.Fs.read_link(path: str) -> str fails { std.sys.IoError }
fn std.sys.Fs.resolve(path: str) -> str fails { std.sys.IoError }
fn std.sys.Fs.exists(path: str) -> bool fails { std.sys.IoError }
fn std.sys.Fs.make_dir_all(path: str) fails { std.sys.IoError }
fn std.sys.Fs.remove_tree(path: str) fails { std.sys.IoError }
fn std.sys.Fs.open(path: str, how: std.sys.OpenHow) -> std.os.Fd from {} fails { std.sys.IoError }
fn std.sys.Fs.read_some(fd: std.os.Fd, mut into: std.bytes.Bytes) -> u64 fails { std.sys.IoError }
fn std.sys.Fs.write_all(fd: std.os.Fd, bytes: [u8]) fails { std.sys.IoError }
fn std.sys.Fs.sync(fd: std.os.Fd, how: std.os.SyncMode) fails { std.sys.IoError }
fn std.sys.Fs.lock(fd: std.os.Fd, how: std.os.FlockMode) fails { std.sys.IoError }
fn std.sys.Fs.size(fd: std.os.Fd) -> u64 fails { std.sys.IoError }
fn std.sys.Fs.read_at(fd: std.os.Fd, at: u64, len: u64, mut into: std.bytes.Bytes) -> u64 fails { std.sys.IoError }
fn std.sys.Fs.write_at(fd: std.os.Fd, at: u64, bytes: [u8]) -> u64 fails { std.sys.IoError }
fn std.sys.Fs.truncate(fd: std.os.Fd, len: u64) fails { std.sys.IoError }
fn std.sys.Fs.temp_seed(leaf: str) -> (i32, u64)
fn std.sys.Fs.copy_file_with(from: str, to: str, opts: std.sys.CopyOptions) -> u64 fails { std.sys.IoError }
fn std.sys.Fs.native_fd(fd: std.os.Fd) -> std.Option<std.sys.NativeFileFd> from { fd }
fn std.sys.Fs.allow_native_child_mutations(_dir: std.os.Fd) -> bool
fn std.sys.Fs.close(move fd: std.os.Fd) fails { std.sys.IoError }
fn std.sys.Fs.open_mode_os(path: std.path.OsPath, how: std.sys.OpenHow, mode: u32) -> std.os.Fd from {} fails { std.sys.IoError }
fn std.sys.Fs.read_into_os(path: std.path.OsPath, mut into: std.bytes.Bytes) fails { std.sys.IoError }
fn std.sys.Fs.write_os(path: std.path.OsPath, bytes: std.Vec<u8>) fails { std.sys.IoError }
fn std.sys.Fs.stat_os(path: std.path.OsPath) -> std.sys.Stat fails { std.sys.IoError }
fn std.sys.Fs.stat_follow_os(path: std.path.OsPath) -> std.sys.Stat fails { std.sys.IoError }
fn std.sys.Fs.exists_os(path: std.path.OsPath) -> bool fails { std.sys.IoError }
fn std.sys.Fs.remove_os(path: std.path.OsPath) fails { std.sys.IoError }
fn std.sys.Fs.rename_os(from: std.path.OsPath, to: std.path.OsPath) fails { std.sys.IoError }
fn std.sys.Fs.link_os(from: std.path.OsPath, to: std.path.OsPath) fails { std.sys.IoError }
fn std.sys.Fs.symlink(_target: str, link: str) fails { std.sys.IoError }
fn std.sys.Fs.create_dir_mode_os(path: std.path.OsPath, mode: u32) fails { std.sys.IoError }
fn std.sys.Fs.sync_dir_os(dir: std.path.OsPath) fails { std.sys.IoError }
fn std.sys.Fs.mmap_ro_os(path: std.path.OsPath) -> std.ReadMap from {} fails { std.sys.IoError }
fn std.sys.Fs.mmap_ro_fd(fd: std.os.Fd) -> std.ReadMap from {} fails { std.sys.IoError }
fn std.sys.Fs.mmap_shm_ro_fd(fd: std.os.Fd) -> std.SharedReadMap from {} fails { std.sys.IoError }
fn std.sys.Fs.read_some_max(_fd: std.os.Fd, mut _into: std.bytes.Bytes, _max_bytes: u64) -> u64 fails { std.sys.IoError }
fn std.sys.Fs.exchange(_from: str, _to: str) fails { std.sys.IoError }
fn std.sys.Fs.set_times(path: str, _atime: std.sys.FileTime, _mtime: std.sys.FileTime) fails { std.sys.IoError }
fn std.sys.Fs.set_times_nofollow(path: str, _atime: std.sys.FileTime, _mtime: std.sys.FileTime) fails { std.sys.IoError }
fn std.sys.Fs.set_times_fd(_fd: std.os.Fd, _atime: std.sys.FileTime, _mtime: std.sys.FileTime) fails { std.sys.IoError }
const std.sys.READ_SPARE: u64 = 4096
const std.sys.MAX_FILE_LEN: u64 = 9223372036854775807
const std.sys.COPY_CHUNK: u64 = 65_536
enum std.sys.CopyOverwrite { Replace, FailIfExists }
enum std.sys.CopyMode { Preserve, Default }
struct std.sys.CopyOptions { overwrite: std.sys.CopyOverwrite = std.sys.CopyOverwrite.Replace, mode: std.sys.CopyMode = std.sys.CopyMode.Preserve }
enum std.sys.OpenHow { Read, ReadNonBlock, ReadNonBlockNoFollow, WriteOnly, WriteOnlyNoFollow, ReadWrite, ReadWriteCreate, ReadWriteCreateNoFollow, ReadCreate, Truncate, Append, CreateNew, ReadWriteNoFollow, ReadWriteCreateNew, ReadWriteCreateTrunc }
fn std.sys.open_flags(how: std.sys.OpenHow) -> i32
fn std.sys.file_time_to_timespec(t: std.sys.FileTime) -> std.os.Timespec
layer std.sys.SystemFs: std.sys.Fs
fn std.sys.os_path_vkey(path: std.path.OsPath) -> str fails { std.sys.IoError }
fn std.sys.Fs.lstat(path: str) -> std.sys.Stat needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.Fs.open_os(path: std.path.OsPath, how: std.sys.OpenHow) -> std.os.Fd needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.Fs.read_os(path: std.path.OsPath) -> std.Vec<u8> needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.Fs.read_text_os(path: std.path.OsPath) -> str needs { std.sys.Fs } fails { std.sys.IoError, std.Malformed }
fn std.sys.Fs.create_dir(path: str) needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.Fs.create_dir_os(path: std.path.OsPath) needs { std.sys.Fs } fails { std.sys.IoError }
linear struct std.sys.AtomicFile { .. }
fn std.sys.AtomicFile.create_os(path: std.path.OsPath, mode: u32) -> std.sys.AtomicFile needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.AtomicFile.create(path: str, mode: u32) -> std.sys.AtomicFile needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.AtomicFile.borrow_fd(f: std.sys.AtomicFile) -> std.os.BorrowedFd
fn std.sys.AtomicFile.temp_path(f: std.sys.AtomicFile) -> std.path.OsPath
fn std.sys.AtomicFile.write_all(f: std.sys.AtomicFile, bytes: [u8]) needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.AtomicFile.abort(move f: std.sys.AtomicFile) needs { std.sys.Fs }
fn std.sys.AtomicFile.into_parts(move f: std.sys.AtomicFile) -> (std.path.OsPath, std.os.Fd)
enum std.sys.AtomicCommitError { Sync { error: std.sys.IoError }, Close { error: std.sys.IoError }, Rename { error: std.sys.IoError }, SyncDir { error: std.sys.IoError } }
fn std.sys.AtomicCommitError.is_published(e: std.sys.AtomicCommitError) -> bool
fn std.sys.AtomicCommitError.into_io_error(move e: std.sys.AtomicCommitError) -> std.sys.IoError
fn std.sys.AtomicFile.commit_with(move f: std.sys.AtomicFile, sync: std.Option<std.os.SyncMode>,) needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.AtomicFile.commit(move f: std.sys.AtomicFile) needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.AtomicFile.commit_durable_staged(move f: std.sys.AtomicFile, mode: std.os.SyncMode) needs { std.sys.Fs } fails { std.sys.AtomicCommitError }
fn std.sys.AtomicFile.commit_durable(move f: std.sys.AtomicFile, mode: std.os.SyncMode) needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.Fs.write_atomic_os(path: std.path.OsPath, bytes: [u8]) needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.Fs.write_atomic(path: str, bytes: [u8]) needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.Fs.write_durable(path: str, bytes: [u8], mode: std.os.SyncMode) needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.Fs.write_durable_os(path: std.path.OsPath, bytes: [u8], mode: std.os.SyncMode) needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.Fs.read_exact_at(fd: std.os.Fd, at: u64, len: u64) -> Vec<u8> needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.Fs.with_lock<R>(path: str, mode: std.os.FlockMode, f: () -> R from { f } fails E) -> R needs { std.sys.Fs } fails { std.sys.IoError, E }
fn std.resolve_next_is_parent(w: std.path.ResolveWalk) -> bool
fn std.sys.resolve_needs_cwd_in(flavor: std.path.PathFlavor, path: str) -> bool
fn std.sys.Fs.copy_file(from: str, to: str) -> u64 needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.write_text(path: str, text: str) needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.set_file_mode(fd: std.os.Fd, mode: u32) needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.close_quiet(move fd: std.os.Fd) needs { std.sys.Fs }
fn std.sys.Fs.close_quiet(move fd: std.os.Fd) needs { std.sys.Fs }
fn std.sys.Fs.read_regular_bounded_fd(fd: std.os.Fd, max_bytes: u64) -> std.bytes.Bytes needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.Fs.read_regular_bounded(path: str, max_bytes: u64) -> std.bytes.Bytes needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.Fs.read_regular_bounded_nofollow(path: str, max_bytes: u64) -> std.bytes.Bytes needs { std.sys.Fs } fails { std.sys.IoError }
linear struct std.sys.Fs.Lock { .. }
enum std.sys.Fs.Lock.Kind { Shared, Exclusive }
fn std.sys.Fs.lock_path(path: str, kind: Fs.Lock.Kind = .Exclusive) -> Fs.Lock needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.Fs.try_lock_path(path: str, kind: Fs.Lock.Kind = .Exclusive) -> Option<Fs.Lock> needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.Fs.lock_path_within(path: str, timeout: std.time.Duration, kind: Fs.Lock.Kind = .Exclusive,) -> Fs.Lock needs { std.sys.Fs, std.sys.Clock } fails { std.sys.IoError }
fn std.sys.Fs.Lock.release(move lock: Fs.Lock) needs { std.sys.Fs }
shareable extern service std.sys.FsSys
fn std.sys.FsSys.mkdir(path: str, mode: u32) -> i32 fails { std.os.Errno } = "mkdir"
fn std.sys.FsSys.rmdir(path: str) -> i32 fails { std.os.Errno } = "rmdir"
fn std.sys.FsSys.readlink(path: str, mut buf: [u8]) -> i64 fails { std.os.Errno } = "readlink"
fn std.sys.FsSys.getpid() -> i32 = "getpid"
fn std.sys.FsSys.lstat(path: str, mut st: std.sys.CStat) -> i32 fails { std.os.Errno } = "lstat"
fn std.sys.FsSys.getdirentries(fd: i32, mut buf: [u8], mut base: std.sys.DirSeek) -> i64 fails { std.os.Errno } = "__getdirentries64"
fn std.sys.FsSys.getcwd(mut buf: [u8]) -> u64 = "getcwd"
fn std.sys.FsSys.link(from: str, to: str) -> i32 fails { std.os.Errno } = "link"
fn std.sys.FsSys.ftruncate(fd: i32, len: i64) -> i32 fails { std.os.Errno } = "ftruncate"
fn std.sys.FsSys.fchmod(fd: i32, mode: u32) -> i32 fails { std.os.Errno } = "fchmod"
fn std.sys.FsSys.fclonefileat(src_fd: i32, dst_dirfd: i32, dst: str, flags: u32) -> i32 fails { std.os.Errno } = "fclonefileat"
fn std.sys.FsSys.copy_file_range(fd_in: i32, mut off_in: i64, fd_out: i32, mut off_out: i64, len: u64, flags: u32) -> i64 fails { std.os.Errno } = "copy_file_range"
fn std.sys.FsSys.posix_fallocate(fd: i32, offset: i64, len: i64) -> i32 = "posix_fallocate"
fn std.sys.FsSys.renamex_np(from: str, to: str, flags: u32) -> i32 fails { std.os.Errno } = "renamex_np"
const std.os.O_RDONLY: i32 = 0
const std.os.O_WRONLY: i32 = 1
const std.os.O_RDWR: i32 = 2
const std.os.O_NONBLOCK: i32 = if std.os.linux() { 2048 } else { 4 }
const std.os.O_APPEND: i32 = if std.os.linux() { 1024 } else { 8 }
const std.os.O_CREAT: i32 = if std.os.linux() { 64 } else { 512 }
const std.os.O_TRUNC: i32 = if std.os.linux() { 512 } else { 1024 }
const std.os.O_EXCL: i32 = if std.os.linux() { 128 } else { 2048 }
const std.os.O_CLOEXEC: i32 = if std.os.linux() { 524288 } else { 16777216 }
const std.os.O_EXLOCK: i32 = 32
const std.os.F_SETFD: i32 = 2
const std.os.FD_CLOEXEC: i32 = 1
const std.os.F_GETFL: i32 = 3
const std.os.F_SETFL: i32 = 4
const std.os.F_FULLFSYNC: i32 = 51
const std.os.F_BARRIERFSYNC: i32 = 85
const std.os.F_PREALLOCATE: i32 = 42
const std.os.LOCK_SH: i32 = 1
const std.os.LOCK_EX: i32 = 2
const std.os.LOCK_NB: i32 = 4
const std.os.LOCK_UN: i32 = 8
const std.os.RENAME_NOREPLACE: u32 = 1u32
const std.os.RENAME_EXCHANGE: u32 = 2u32
const std.os.RENAME_SWAP: u32 = 2u32
const std.os.RENAME_EXCL: u32 = 4u32
fn std.os.current_pid() -> u32
fn std.os.mkdir(path: str, mode: u32) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.rmdir(path: str) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.fchmod(raw_fd: i32, mode: u32) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.close_quiet(move fd: std.os.Fd) needs { std.os.Libc }
fn std.os.unlink_quiet(path: str) needs { std.os.Libc }
fn std.os.open(path: str, flags: i32, mode: u32) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
const std.os.IO_MAX: u64 = 1073741824
fn std.os.io_end(at: u64, end: u64) -> u64
fn std.os.read(fd: std.os.Fd, mut buf: [u8]) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.os.write_raw_all(raw: i32, bytes: [u8]) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.write_all(fd: std.os.Fd, bytes: [u8]) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.read_file(path: str, mut into: std.bytes.Bytes) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.read_stdin(mut into: std.bytes.Bytes) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.regular_file_size(fd: std.os.Fd) -> u64 needs { std.os.Libc }
fn std.os.unlink(path: str) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.rename(from: str, to: str) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.exchange(from: str, to: str) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.link(from: str, to: str) needs { std.os.Libc } fails { std.os.Errno }
const std.os.F_OFD_GETLK: i32 = if std.os.linux() { 36 } else { 92 }
const std.os.F_OFD_SETLK: i32 = if std.os.linux() { 37 } else { 90 }
const std.os.F_RDLCK: i32 = if std.os.linux() { 0 } else { 1 }
const std.os.F_WRLCK: i32 = if std.os.linux() { 1 } else { 3 }
const std.os.F_UNLCK: i32 = 2
enum std.os.FlockMode { Shared, SharedNonBlocking, Exclusive, ExclusiveNonBlocking, RangeShared { start: u64, len: u64 }, RangeExclusive { start: u64, len: u64 }, RangeTestExclusive { start: u64, len: u64 }, RangeUnlock { start: u64, len: u64 }, Unlock }
fn std.os.flock_flags(mode: std.os.FlockMode) -> i32
fn std.os.flock(fd: std.os.Fd, mode: std.os.FlockMode) needs { std.os.Libc } fails { std.os.Errno }
enum std.os.SyncMode { Ordered, Stable }
fn std.os.full_sync_unsupported(code: i32) -> bool
fn std.os.preallocate(fd: std.os.Fd, len: u64) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.sync(fd: std.os.Fd) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.sync_ordered(fd: std.os.Fd) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.sync_as(fd: std.os.Fd, mode: std.os.SyncMode) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.sync_dir(dir: str) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.mmap_ro(path: str) -> std.ReadMap needs { std.os.Libc } fails { std.os.Errno }
fn std.os.mmap_ro_prefix(path: str, prefix: u64) -> std.ReadMap needs { std.os.Libc } fails { std.os.Errno }
fn std.os.read_file_bytes(path: [u8], mut into: std.bytes.Bytes) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.sync_dir_bytes(dir: [u8]) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.mmap_ro_bytes(path: [u8]) -> std.ReadMap needs { std.os.Libc } fails { std.os.Errno }
fn std.sys.mmap_shm_rw_fd(fd: std.os.Fd) -> std.SharedReadWriteMap needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.write_at_non_append_fd(fd: std.os.Fd, at: u64, bytes: [u8]) -> u64 needs { std.sys.Fs } fails { std.sys.IoError }
const std.os.SELF_BUF_LEN: u32 = 1024
struct std.os.SelfBuf { bytes: [u8; 1024] }
fn std.os.self_end(b: std.os.SelfBuf) -> Option<u64>
fn std.os.self_path() -> str needs { std.os.Libc } fails { std.os.Errno }
fn std.os.clone_unsupported(code: i32) -> bool
fn std.os.copy_range_unsupported(code: i32) -> bool
fn std.os.clone_file_fd_to_path(src_fd: std.os.Fd, dst_path: str) -> bool needs { std.os.Libc } fails { std.os.Errno }
fn std.os.copy_file_range_all(src_fd: std.os.Fd, dst_fd: std.os.Fd) -> Option<u64> needs { std.os.Libc } fails { std.os.Errno }
fn std.os.physical_path(path: str) -> str needs { std.os.Libc } fails { std.os.Errno }
struct std.sys.CStat { words: [i64; 18] }
struct std.sys.StatLayout { dev_mask: u64, rdev_at: u64, rdev_mask: u64, mode_at: u64, mode_shift: i64, nlink_at: u64, nlink_shift: u64, nlink_mask: u64, size_at: u64, blocks_at: u64, atime_at: u64, mtime_at: u64, ctime_at: u64, ino_at: u64, uid_at: u64, uid_shift: u64, gid_at: u64, gid_shift: u64, flags_at: u64, flags_shift: u64, birth_at: Option<u64> }
fn std.sys.stat_layout() -> std.sys.StatLayout
fn std.sys.wasi_stat_layout() -> std.sys.StatLayout
fn std.sys.linux_stat_layout(arch: std.os.CpuArch) -> std.sys.StatLayout
struct std.sys.CDirent { ino: u64, rest: [u8; 1040] }
struct std.sys.DirentLayout { rec_at: u64, namlen_at: Option<u64>, type_at: u64, name_at: u64 }
fn std.sys.dirent_layout() -> std.sys.DirentLayout
fn std.os.lstat_code(path: str, mut st: std.sys.CStat) -> i32 needs { std.os.Libc }
fn std.os.lstat(path: str) -> std.sys.CStat needs { std.os.Libc } fails { std.os.Errno }
fn std.sys.zero_stat() -> std.sys.CStat
fn std.sys.stat_mode(st: std.sys.CStat) -> u16
fn std.sys.stat_size(st: std.sys.CStat) -> i64
fn std.sys.stat_of(mode: u16, size: i64) -> std.sys.CStat
fn std.sys.put_stat(mut words: [i64; 18], mode: i64, size: i64)
fn std.sys.stat_timespec_wasi(st: std.sys.CStat, at: u64) -> std.os.Timespec
fn std.stat_timespec_at(st: std.sys.CStat, at: u64) -> std.os.Timespec
fn std.sys.stat_atime(st: std.sys.CStat) -> std.os.Timespec
fn std.sys.stat_mtime(st: std.sys.CStat) -> std.os.Timespec
fn std.sys.stat_ino(st: std.sys.CStat) -> u64
fn std.sys.stat_uid(st: std.sys.CStat) -> u32
fn std.sys.stat_gid(st: std.sys.CStat) -> u32
fn std.sys.stat_ctime_wasi(st: std.sys.CStat) -> std.os.Timespec
fn std.sys.stat_ctime(st: std.sys.CStat) -> std.os.Timespec
fn std.sys.stat_birth_of(st: std.sys.CStat, n: std.sys.StatLayout) -> Option<std.os.Timespec>
fn std.sys.stat_birth(st: std.sys.CStat) -> Option<std.os.Timespec>
fn std.stat_number(st: std.sys.CStat) -> std.sys.FileId
fn std.sys.stat_dev(st: std.sys.CStat) -> u64
fn std.sys.stat_rdev(st: std.sys.CStat) -> u64
fn std.sys.stat_nlink(st: std.sys.CStat) -> u64
fn std.sys.stat_blocks(st: std.sys.CStat) -> i64
fn std.sys.stat_flags(st: std.sys.CStat) -> u32
fn std.sys.stat_meta(st: std.sys.CStat) -> std.sys.Stat
fn std.sys.entry_type(e: std.sys.CDirent) -> u8
struct std.sys.DirSeek { pos: i64 }
struct std.os.DirListing { entries: Vec<std.sys.DirEntry>, invalid: Vec<Vec<u8>> }
fn std.os.list_dir_lossless(path: str) -> std.os.DirListing needs { std.os.Libc } fails { std.os.Errno }
fn std.os.list_dir(path: str) -> Vec<std.sys.DirEntry> needs { std.os.Libc } fails { std.os.Errno }
fn std.sys.cwd() -> str needs { std.sys.FsSys } fails { std.sys.IoError }
enum std.os.Durability { Synced, RenameOnly }
fn std.os.temp_name_in(flavor: std.path.PathFlavor, dir: str, leaf: str, pid: i32, n: u64) -> str
fn std.os.temp_name(dir: str, leaf: str, pid: i32, n: u64) -> str
fn std.os.replace_preserves_mode(target_os: u8, durability: std.os.Durability) -> bool
fn std.os.replace_file(path: str, bytes: [u8], durability: std.os.Durability) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.save_atomic(path: str, bytes: [u8]) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.lock_file(path: str) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.lock_file_blocking(path: str) -> std.os.Fd needs { std.os.Libc } fails { std.os.Errno }
fn std.os.exists(path: str) -> bool needs { std.os.Libc } fails { std.os.Errno }
fn std.os.mkdir_all(path: str) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.DirFd.clear_tree(dir: std.os.DirFd) needs { std.os.Libc } fails { std.os.Errno }
fn std.remove_tree_target_in(flavor: std.path.PathFlavor, path: str) -> str fails { std.os.Errno }
fn std.remove_tree_target(path: str) -> str fails { std.os.Errno }
fn std.os.remove_all(path: str) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.temp_dir_base_in(flavor: std.path.PathFlavor, dir: str, win_temp: str, win_tmp: str) -> str
fn std.os.temp_dir(dir: str, what: str) -> str needs { std.os.Libc } fails { std.os.Errno }
fn std.os.temp_name_bytes_in(flavor: std.path.PathFlavor, dir: [u8], leaf: [u8], pid: i32, n: u64,) -> std.path.OsPath
fn std.os.replace_file_bytes_with_mode(path: [u8], bytes: [u8], durability: std.os.Durability, create_mode: u32,) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.replace_file_bytes(path: [u8], bytes: [u8], durability: std.os.Durability,) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.save_atomic_bytes(path: [u8], bytes: [u8]) needs { std.os.Libc } fails { std.os.Errno }
fn std.os.exists_bytes(path: [u8]) -> bool needs { std.os.Libc } fails { std.os.Errno }
service std.sys.Env default std.sys.SystemEnv
fn std.sys.Env.var(name: str) -> std.Option<str>
fn std.sys.Env.var_bytes(name: str) -> std.Option<std.bytes.Bytes>
fn std.sys.Env.vars_bytes() -> Vec<std.sys.EnvEntryBytes>
fn std.sys.Env.arg(i: u64) -> std.Option<str>
fn std.sys.Env.arg0_bytes() -> std.Option<std.bytes.Bytes>
fn std.sys.Env.arg_bytes(i: u64) -> std.Option<std.bytes.Bytes>
fn std.sys.Env.hostname() -> str fails { std.sys.IoError }
fn std.sys.env_knob(suffix: str) -> std.Option<str> needs { std.sys.Env }
extern service std.sys.EnvSys
fn std.sys.EnvSys.getenv(name: str) -> std.Option<str> = "getenv"
fn std.sys.EnvSys.getenv_cstr(name: std.ffi.CStr) -> std.Option<str> = "getenv"
fn std.sys.uts_nodename(name: std.os.UtsName) -> str fails { std.Malformed }
layer std.sys.SystemEnv: std.sys.Env
layer std.sys.Env.Snapshot: std.sys.Env
shareable service std.sys.Stdio default std.sys.SystemStdio
fn std.sys.Stdio.read_in(mut into: std.bytes.Bytes) -> u64 fails { std.sys.IoError }
fn std.sys.Stdio.write_out(bytes: [u8]) fails { std.sys.IoError }
fn std.sys.Stdio.write_err_bytes(bytes: [u8]) fails { std.sys.IoError }
fn std.sys.Stdio.eprintln(s: str)
fn std.sys.Stdio.is_tty(fd: i32) -> bool
fn std.sys.Stdio.read_in_max(mut _into: std.bytes.Bytes, _max_bytes: u64) -> u64 fails { std.sys.IoError }
fn std.sys.Stdio.write_out_no_sigpipe(bytes: [u8]) fails { std.sys.IoError }
fn std.sys.Stdio.write_err_bytes_no_sigpipe(bytes: [u8]) fails { std.sys.IoError }
layer std.sys.SystemStdio: std.sys.Stdio
fn std.sys.IoError.with_path(e: std.sys.IoError, label: str) -> std.sys.IoError
fn std.sys.IoKind.is_interrupted(kind: std.sys.IoKind) -> bool
fn std.sys.IoError.is_interrupted(e: std.sys.IoError) -> bool
fn std.sys.Stdio.read_all_bytes(cap: u64) -> std.bytes.Bytes needs { std.sys.Stdio } fails { std.sys.IoError }
fn std.sys.Stdio.write_out_or_broken_pipe(bytes: [u8]) -> bool needs { std.sys.Stdio } fails { std.sys.IoError }
fn std.sys.stdin_stat() -> std.Option<std.sys.Stat> needs { std.sys.Fs }
fn std.sys.Stdio.stdin_stat() -> Option<std.sys.Stat> needs { std.sys.Fs }
fn std.sys.stdin_size() -> u64 needs { std.sys.Fs }
struct std.sys.Winsize { rows: u16, cols: u16, x_pixels: u16, y_pixels: u16 }
struct std.sys.TtyMode { words: [u64; 9] }
const std.os.TIOCGWINSZ: u64 = if std.os.linux() { 0x5413 } else { 0x40087468 }
const std.os.TCSANOW: i32 = 0
const std.os.TCSADRAIN: i32 = 1
const std.os.TCSAFLUSH: i32 = 2
service std.sys.Tty default std.sys.Tty.Live
fn std.sys.Tty.winsize(fd: std.os.Fd) -> std.sys.Winsize fails { std.sys.IoError }
fn std.sys.Tty.raw_mode(fd: std.os.Fd) -> std.sys.TtyMode fails { std.sys.IoError }
fn std.sys.Tty.restore(fd: std.os.Fd, mode: std.sys.TtyMode) fails { std.sys.IoError }
fn std.sys.Tty.prompt_no_echo(prompt: str, max_bytes: u64,) -> std.bytes.Bytes needs { std.sys.Stdio, std.sys.Tty } fails { std.sys.IoError }
layer std.sys.Tty.Live: std.sys.Tty
layer std.sys.Host = { std.sys.SystemFs, std.sys.Clock.Live, std.sys.SystemProcess, std.sys.Net.Live, std.sys.Unix.Live, std.sys.Dns.Live, std.sys.Poll.Live, std.sys.Signals.Live, std.sys.SystemEnv, std.sys.SystemStdio, std.sys.Tty.Live, std.sys.Random.Live, std.sys.TlsRoots.Live }
fn std.sys.host_is_windows() -> bool needs { std.sys.Env }
fn std.sys.home_dir_for(flavor: std.path.PathFlavor) -> std.Option<str> needs { std.sys.Env }
fn std.sys.home_dir() -> std.Option<str> needs { std.sys.Env }
fn std.sys.cache_dir_for(flavor: std.path.PathFlavor) -> std.Option<str> needs { std.sys.Env }
fn std.sys.cache_dir() -> std.Option<str> needs { std.sys.Env }
fn std.sys.config_dir_for(flavor: std.path.PathFlavor) -> std.Option<str> needs { std.sys.Env }
fn std.sys.config_dir() -> std.Option<str> needs { std.sys.Env }
fn std.sys.state_dir_for(flavor: std.path.PathFlavor) -> std.Option<str> needs { std.sys.Env }
fn std.sys.state_dir() -> std.Option<str> needs { std.sys.Env }
fn std.sys.temp_dir_for(flavor: std.path.PathFlavor) -> str needs { std.sys.Env }
fn std.sys.temp_dir() -> str needs { std.sys.Env }
struct std.sys.Ipv4Addr { addr: u32 }
const std.sys.Ipv4Addr.LOCALHOST: std.sys.Ipv4Addr = std.sys.Ipv4Addr { addr: 0x7f00_0001 }
const std.sys.Ipv4Addr.UNSPECIFIED: std.sys.Ipv4Addr = std.sys.Ipv4Addr { addr: 0 }
struct std.sys.Ipv6Addr { hi: u64, lo: u64 }
const std.sys.Ipv6Addr.LOCALHOST: std.sys.Ipv6Addr = std.sys.Ipv6Addr { hi: 0, lo: 1 }
const std.sys.Ipv6Addr.UNSPECIFIED: std.sys.Ipv6Addr = std.sys.Ipv6Addr { hi: 0, lo: 0 }
enum std.sys.IpFamily { V4, V6 }
enum std.sys.IpAddr { V4(std.sys.Ipv4Addr), V6(std.sys.Ipv6Addr) }
fn std.sys.Ipv4Addr.from_bits(bits: u32) -> std.sys.Ipv4Addr
fn std.sys.Ipv4Addr.bits(ip: std.sys.Ipv4Addr) -> u32
fn std.sys.Ipv4Addr.from_octets(octets: [u8; 4]) -> std.sys.Ipv4Addr
fn std.sys.Ipv4Addr.octets(ip: std.sys.Ipv4Addr) -> [u8; 4]
fn std.sys.Ipv4Addr.text(ip: std.sys.Ipv4Addr) -> str
impl std.Show for std.sys.Ipv4Addr
fn std.sys.Ipv6Addr.from_octets(bytes: [u8; 16]) -> std.sys.Ipv6Addr
fn std.sys.Ipv6Addr.octets(ip: std.sys.Ipv6Addr) -> [u8; 16]
fn std.sys.Ipv6Addr.text(ip: std.sys.Ipv6Addr) -> str
impl std.Show for std.sys.Ipv6Addr
fn std.sys.IpAddr.family(ip: std.sys.IpAddr) -> std.sys.IpFamily
fn std.sys.IpAddr.text(ip: std.sys.IpAddr) -> str
impl std.Show for std.sys.IpAddr
fn std.sys.Ipv4Addr.parse_bytes(bs: [u8]) -> std.sys.Ipv4Addr fails { std.Malformed }
fn std.sys.Ipv4Addr.parse(s: str) -> std.sys.Ipv4Addr fails { std.Malformed }
fn std.sys.Ipv6Addr.parse_bytes(bs: [u8]) -> std.sys.Ipv6Addr fails { std.Malformed }
fn std.sys.Ipv6Addr.parse(s: str) -> std.sys.Ipv6Addr fails { std.Malformed }
fn std.sys.IpAddr.parse_bytes(bs: [u8]) -> std.sys.IpAddr fails { std.Malformed }
fn std.sys.IpAddr.parse(s: str) -> std.sys.IpAddr fails { std.Malformed }
enum std.sys.SockKind { Stream, Datagram }
fn std.sys.sock_type(kind: std.sys.SockKind) -> i32
struct std.sys.DatagramInfo { addr: std.sys.SocketAddr, len: u64 }
struct std.sys.NativeSocketFd { .. }
shareable service std.sys.Net default std.sys.Net.Live
fn std.sys.Net.socket(family: std.sys.IpFamily, kind: std.sys.SockKind) -> std.os.Fd from {} fails { std.sys.IoError }
fn std.sys.Net.listen(addr: std.sys.SocketAddr, options: std.sys.ListenOptions) -> std.os.Fd from {} fails { std.sys.IoError }
fn std.sys.Net.accept(listener: std.os.Fd) -> std.os.Fd from {} fails { std.sys.IoError }
fn std.sys.Net.accept_nonblocking(listener: std.os.Fd) -> std.os.Fd from {} fails { std.sys.IoError }
fn std.sys.Net.connect(addr: std.sys.SocketAddr, timeout: Option<std.os.Timespec>) -> std.os.Fd from {} fails { std.sys.IoError }
fn std.sys.Net.connect_start(addr: std.sys.SocketAddr) -> std.os.TcpConnectStart from {} fails { std.sys.IoError }
fn std.sys.Net.connect_finish(fd: std.os.Fd) fails { std.sys.IoError }
fn std.sys.Net.set_nonblocking(fd: std.os.Fd, on: bool) fails { std.sys.IoError }
fn std.sys.Net.local_port(fd: std.os.Fd) -> u16 fails { std.sys.IoError }
fn std.sys.Net.send(fd: std.os.Fd, bytes: [u8]) fails { std.sys.IoError }
fn std.sys.Net.send_from(fd: std.os.Fd, tx: std.bytes.Bytes, from: u64) -> u64 fails { std.sys.IoError }
fn std.sys.Net.send_vectored2(fd: std.os.Fd, a: [u8], b: [u8]) -> u64 fails { std.sys.IoError }
fn std.sys.Net.try_sendfile_os(fd: std.os.Fd, file: std.sys.NativeFileFd, offset: u64, len: u64) -> Option<u64> fails { std.sys.IoError }
fn std.sys.Net.native_fd(fd: std.os.Fd) -> Option<std.sys.NativeSocketFd> from { fd }
fn std.sys.Net.recv_upto(fd: std.os.Fd, mut into: std.bytes.Bytes, max_bytes: u64) -> u64 fails { std.sys.IoError }
fn std.sys.Net.readable(fd: std.os.Fd) -> u64 fails { std.sys.IoError }
fn std.sys.Net.shutdown_write(fd: std.os.Fd) fails { std.sys.IoError }
fn std.sys.Net.bind(fd: std.os.Fd, addr: std.sys.SocketAddr) fails { std.sys.IoError }
fn std.sys.Net.send_to(fd: std.os.Fd, addr: std.sys.SocketAddr, bytes: [u8]) -> u64 fails { std.sys.IoError }
fn std.sys.Net.recv_from(fd: std.os.Fd, mut into: std.bytes.Bytes, max: u64) -> std.sys.DatagramInfo fails { std.sys.IoError }
fn std.sys.Net.local_addrs() -> Vec<std.sys.Ipv4Addr> fails { std.sys.IoError }
fn std.sys.Net.join_multicast_v4(_fd: std.os.Fd, _multiaddr: std.sys.Ipv4Addr, _interface: std.sys.Ipv4Addr) fails { std.sys.IoError }
fn std.sys.Net.set_mark(_fd: std.os.Fd, _mark: u32) fails { std.sys.IoError }
fn std.sys.Net.set_broadcast(_fd: std.os.Fd, _on: bool) fails { std.sys.IoError }
fn std.sys.Net.connect_fd(_fd: std.os.Fd, _addr: std.sys.SocketAddr) fails { std.sys.IoError }
fn std.sys.Net.close(move fd: std.os.Fd) fails { std.sys.IoError }
fn std.sys.Net.recv(fd: std.os.Fd, mut into: std.bytes.Bytes) -> u64 needs { std.sys.Net } fails { std.sys.IoError }
fn std.sys.Net.sendfile(fd: std.os.Fd, file: std.os.Fd, offset: u64, len: u64,) -> u64 needs { std.sys.Net, std.sys.Fs } fails { std.sys.IoError }
layer std.sys.Net.Live: std.sys.Net
struct std.sys.ListenOptions { reuse_addr: bool = true, reuse_port: bool = false, backlog: i32 = 128, v6_only: Option<bool> = .None }
fn std.sys.Net.close_quiet(move fd: std.os.Fd) needs { std.sys.Net }
fn std.sys.bind_udp(addr: std.sys.SocketAddr) -> std.os.Fd from {} needs { std.sys.Net } fails { std.sys.IoError }
fn std.sys.dial_udp(addr: std.sys.SocketAddr) -> std.os.Fd from {} needs { std.sys.Net } fails { std.sys.IoError }
const std.sys.PAL_WATCH_WIN_BUF_OFF: u64 = 64u64
const std.sys.PAL_WATCH_WIN_BUF_CAP: u32 = 64512u32
const std.sys.PAL_WATCH_WIN_CELL_BYTES: u64 = 64u64 + 64512u64
const std.sys.PAL_WATCH_WIN_CELL_ALIGN: u64 = 64u64
const std.sys.PAL_WATCH_WIN_INFINITE: u32 = 0xFFFF_FFFFu32
const std.sys.PAL_WATCH_WIN_NOTIFY_FILTER: u32 = 0x0000_005Fu32
enum std.sys.WinWatchInfoClass { Extended, Basic }
struct std.sys.WinWatchCompletion { key: u64, ov_ptr: u64, internal: u64, transferred: u32 }
struct std.sys.WinWatchOverlapped { ok: bool, transferred: u32, gle: u32 }
struct std.sys.WinWatchPollResult { ok: bool, timed_out: bool, count: u32, gle: u32 }
struct std.sys.WinWatchArmResult { armed: bool, gle: u32 }
struct std.sys.WinWatchCancelResult { cancelled: bool, gle: u32 }
struct std.sys.LinuxWatchHandles { ifd: i32, ep: i32 }
struct std.sys.LinuxWatchGuard { fd: i32, token: u64 }
enum std.sys.LinuxWatchAddKind { Created, Existing, ExistingUnpinned, PinFailed, Ambiguous, Displaced, Failed }
struct std.sys.LinuxWatchAdd { wd: i32, kind: std.sys.LinuxWatchAddKind }
enum std.sys.LinuxWatchHandoffKind { Transferred, Pinned, Displaced, Ambiguous }
struct std.sys.LinuxWatchHandoff { wd: i32, pin_fd: i32, kind: std.sys.LinuxWatchHandoffKind }
enum std.sys.LinuxPinResult { Pinned { fd: i32 }, Displaced, Unavailable }
enum std.sys.LinuxWatchLive { Live, Missing, Unavailable }
struct std.sys.WinWatchPort { .. }
struct std.sys.WinWatchDir { .. }
struct std.sys.WinWatchCell { .. }
fn std.sys.WinWatchCell.owns(cell: std.sys.WinWatchCell, ov_ptr: u64) -> bool
const std.sys.PAL_WATCH_DARWIN_RING_SLOTS: u64 = 4096u64
const std.sys.PAL_WATCH_DARWIN_CTX_ALIGN: u64 = 64u64
const std.sys.PAL_WATCH_DARWIN_CTX_BYTES: u64 = 128u64 + 1056u64 * std.sys.PAL_WATCH_DARWIN_RING_SLOTS
const std.sys.PAL_WATCH_DARWIN_MUST_SCAN_SUBDIRS: u32 = 0x0000_0001u32
const std.sys.PAL_WATCH_DARWIN_USER_DROPPED: u32 = 0x0000_0002u32
const std.sys.PAL_WATCH_DARWIN_KERNEL_DROPPED: u32 = 0x0000_0004u32
const std.sys.PAL_WATCH_DARWIN_EVENT_IDS_WRAPPED: u32 = 0x0000_0008u32
const std.sys.PAL_WATCH_DARWIN_ROOT_CHANGED: u32 = 0x0000_0020u32
const std.sys.PAL_WATCH_DARWIN_MOUNT: u32 = 0x0000_0040u32
const std.sys.PAL_WATCH_DARWIN_UNMOUNT: u32 = 0x0000_0080u32
const std.sys.PAL_WATCH_DARWIN_LOST: u32 = 0x0000_00EFu32
const std.sys.PAL_WATCH_DARWIN_ITEM_CREATED: u32 = 0x0000_0100u32
const std.sys.PAL_WATCH_DARWIN_ITEM_REMOVED: u32 = 0x0000_0200u32
const std.sys.PAL_WATCH_DARWIN_ITEM_INODE_META_MOD: u32 = 0x0000_0400u32
const std.sys.PAL_WATCH_DARWIN_ITEM_RENAMED: u32 = 0x0000_0800u32
const std.sys.PAL_WATCH_DARWIN_ITEM_MODIFIED: u32 = 0x0000_1000u32
const std.sys.PAL_WATCH_DARWIN_ITEM_FINDER_INFO_MOD: u32 = 0x0000_2000u32
const std.sys.PAL_WATCH_DARWIN_ITEM_CHANGE_OWNER: u32 = 0x0000_4000u32
const std.sys.PAL_WATCH_DARWIN_ITEM_XATTR_MOD: u32 = 0x0000_8000u32
const std.sys.PAL_WATCH_DARWIN_ITEM_IS_DIR: u32 = 0x0002_0000u32
struct std.sys.DarwinWatchRecord { flags: u32, event_id: u64 }
struct std.sys.DarwinWatchHandles { .. }
struct std.sys.DarwinWatchCtx { .. }
fn std.sys.pal_watch_darwin_open() -> std.sys.DarwinWatchHandles needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.pal_watch_darwin_close(move h: std.sys.DarwinWatchHandles) needs { std.sys.Fs }
fn std.sys.pal_watch_darwin_canonical(path: str) -> Option<str> needs { std.sys.Fs }
fn std.sys.pal_watch_darwin_started_ns(ctx: std.sys.DarwinWatchCtx) -> i64 needs { std.sys.Fs }
fn std.sys.pal_watch_darwin_stream_open(h: std.sys.DarwinWatchHandles, root: str) -> Option<std.sys.DarwinWatchCtx> needs { std.sys.Fs }
fn std.sys.pal_watch_darwin_stream_stop(h: std.sys.DarwinWatchHandles, c: std.sys.DarwinWatchCtx) needs { std.sys.Fs }
fn std.sys.pal_watch_darwin_queue_barrier(h: std.sys.DarwinWatchHandles) needs { std.sys.Fs }
fn std.sys.pal_watch_darwin_ctx_free(move ctx: std.sys.DarwinWatchCtx) needs { std.sys.Fs }
fn std.sys.pal_watch_darwin_next(c: std.sys.DarwinWatchCtx, mut path: std.bytes.Bytes) -> Option<std.sys.DarwinWatchRecord> needs { std.sys.Fs }
fn std.sys.pal_watch_darwin_take_overrun(ctx: std.sys.DarwinWatchCtx) -> u64 needs { std.sys.Fs }
fn std.sys.pal_watch_darwin_wait(h: std.sys.DarwinWatchHandles, timeout_ms: i32) -> bool needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.pal_watch_linux_open() -> std.sys.LinuxWatchHandles needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.pal_watch_linux_add_watch(ifd: i32, path: [u8], mask: u32) -> i32 needs { std.sys.Fs }
fn std.sys.pal_watch_linux_add_watch_batch(ifd: i32, paths: Vec<std.bytes.Bytes>, mask: u32, mut out_wds: Vec<i32>,) needs { std.sys.Fs }
fn std.sys.pal_watch_linux_list_subdirs(dir: [u8], follow_dir: bool, mut out_names: Vec<std.bytes.Bytes>,) -> bool needs { std.sys.Fs }
fn std.sys.pal_watch_linux_rm_watch(ifd: i32, wd: i32) needs { std.sys.Fs }
fn std.sys.pal_watch_linux_wait(ep: i32, timeout_ms: i32) -> bool needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.pal_watch_linux_read(ifd: i32, mut buf: [u8]) -> i64 needs { std.sys.Fs }
fn std.sys.pal_watch_linux_close(ifd: i32, ep: i32) needs { std.sys.Fs }
fn std.sys.pal_watch_linux_guard_open(ifd: i32, ep: i32) -> std.sys.LinuxWatchGuard needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.pal_watch_linux_guard_owns(guard_ep: i32, fd: i32, tag: u64) -> bool needs { std.sys.Fs }
fn std.sys.pal_watch_linux_handoff_watch(old_ifd: i32, new_ifd: i32, path: [u8], mask: u32, expected_wd: i32,) -> std.sys.LinuxWatchHandoff needs { std.sys.Fs }
fn std.sys.pal_watch_linux_add_watch_fd(ifd: i32, dir_fd: i32, mask: u32,) -> std.sys.LinuxWatchAdd needs { std.sys.Fs }
fn std.sys.pal_watch_linux_pin_if_id(path: [u8], expected: std.sys.FileId, follow: bool,) -> std.sys.LinuxPinResult needs { std.sys.Fs }
fn std.sys.pal_watch_linux_pin_is_live(pin_fd: i32, expected: std.sys.FileId) -> bool needs { std.sys.Fs }
fn std.sys.pal_watch_linux_pin_close(pin_fd: i32) needs { std.sys.Fs }
fn std.sys.pal_watch_linux_ifd_has_watch(ifd: i32, wd: i32, pin_fd: i32, allow_proc: bool,) -> std.sys.LinuxWatchLive needs { std.sys.Fs }
fn std.sys.pal_watch_linux_add_watch_if_id(ifd: i32, path: [u8], mask: u32, expected: std.sys.FileId, allow_proc: bool,) -> std.sys.LinuxWatchAdd needs { std.sys.Fs }
fn std.sys.pal_watch_linux_add_watch_checked(ifd: i32, path: [u8], mask: u32) -> std.sys.LinuxWatchAdd needs { std.sys.Fs }
fn std.sys.pal_watch_linux_add_watch_checked_unproc(ifd: i32, path: [u8], mask: u32) -> std.sys.LinuxWatchAdd needs { std.sys.Fs }
fn std.sys.pal_watch_linux_add_watch_batch_checked(ifd: i32, paths: Vec<std.bytes.Bytes>, mask: u32, mut out: Vec<std.sys.LinuxWatchAdd>,) needs { std.sys.Fs }
fn std.sys.pal_watch_win_iocp_create() -> std.sys.WinWatchPort needs { std.sys.Fs } fails { std.sys.IoError }
fn std.sys.pal_watch_win_open_dir(path: str) -> Option<std.sys.WinWatchDir> needs { std.sys.Fs }
fn std.sys.pal_watch_win_iocp_associate(h_dir: std.sys.WinWatchDir, port: std.sys.WinWatchPort, key: u64) -> bool needs { std.sys.Fs }
fn std.sys.pal_watch_win_cell_alloc() -> Option<std.sys.WinWatchCell> needs { std.sys.Fs }
fn std.sys.pal_watch_win_cell_free(move cell: std.sys.WinWatchCell) needs { std.sys.Fs }
fn std.sys.pal_watch_win_cell_copy(cell: std.sys.WinWatchCell, bytes: u64, mut out: std.bytes.Bytes) needs { std.sys.Fs }
fn std.sys.pal_watch_win_arm(dir: std.sys.WinWatchDir, c: std.sys.WinWatchCell, buf_len: u32, mode: std.sys.WinWatchInfoClass,) -> std.sys.WinWatchArmResult needs { std.sys.Fs }
fn std.sys.pal_watch_win_poll(port: std.sys.WinWatchPort, timeout_ms: u32, mut out: Vec<std.sys.WinWatchCompletion>,) -> std.sys.WinWatchPollResult needs { std.sys.Fs }
fn std.sys.pal_watch_win_overlapped_result(dir: std.sys.WinWatchDir, cell: std.sys.WinWatchCell) -> std.sys.WinWatchOverlapped needs { std.sys.Fs }
fn std.sys.pal_watch_win_cancel(dir: std.sys.WinWatchDir, cell: std.sys.WinWatchCell) -> std.sys.WinWatchCancelResult needs { std.sys.Fs }
fn std.sys.pal_watch_win_handle_count() -> u32 needs { std.sys.Fs }
fn std.sys.pal_watch_win_close_dir(move dir: std.sys.WinWatchDir) needs { std.sys.Fs }
fn std.sys.pal_watch_win_close_port(move port: std.sys.WinWatchPort) needs { std.sys.Fs }
fn std.sys.pal_watch_win_final_path(dir: std.sys.WinWatchDir) -> Option<Vec<u16>> needs { std.sys.Fs }
const std.sys.WIN_SHARE_ALL: u32 = 7u32
const std.sys.WIN_LOCK_OFFSET_LO: u32 = 0x0000_0000u32
const std.sys.WIN_LOCK_OFFSET_HI: u32 = 0x7FFF_FFFFu32
const std.sys.WIN_REPARSE_NAME_SURROGATE_BIT: u32 = 0x2000_0000u32
const std.sys.WIN_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003u32
const std.sys.WIN_REPARSE_TAG_SYMLINK: u32 = 0xA000_000Cu32
const std.sys.WIN_REPARSE_TAG_APPEXECLINK: u32 = 0x8000_001Bu32
struct std.sys.WinOverlapped { internal: u64, internal_high: u64, offset_low: u32, offset_high: u32, h_event: u64 }
struct std.sys.WinFileAttrData { attrs: u32, creation_lo: u32, creation_hi: u32, access_lo: u32, access_hi: u32, write_lo: u32, write_hi: u32, size_hi: u32, size_lo: u32 }
struct std.sys.WinByHandleFileInfo { attrs: u32, creation_lo: u32, creation_hi: u32, access_lo: u32, access_hi: u32, write_lo: u32, write_hi: u32, volume_serial: u32, size_hi: u32, size_lo: u32, nlink: u32, index_hi: u32, index_lo: u32 }
struct std.sys.WinFileBasicInfo { creation_time: i64, last_access_time: i64, last_write_time: i64, change_time: i64, file_attributes: u32, _pad: u32 }
struct std.sys.WinFileStandardInfo { alloc_size: i64, eof_size: i64, num_links: u32, delete_pending: u8, dir: u8, _pad: u16 }
struct std.sys.WinFileAttrTagInfo { attrs: u32, reparse_tag: u32 }
struct std.sys.WinFindDataW { attrs: u32, creation_lo: u32, creation_hi: u32, access_lo: u32, access_hi: u32, write_lo: u32, write_hi: u32, size_hi: u32, size_lo: u32, reserved0: u32, reserved1: u32, file_name: [u16; 260], alt_file_name: [u16; 14] }
fn std.sys.win_fstat(raw: i32, mut st: std.sys.CStat) needs { std.os.Libc } fails { std.os.Errno }
fn std.sys.win_lstat(path: str, mut st: std.sys.CStat) needs { std.os.Libc } fails { std.os.Errno }
fn std.sys.win_stat(path: str, mut st: std.sys.CStat) needs { std.os.Libc } fails { std.os.Errno }
fn std.sys.win_ntstatus_to_errno(status: u32) -> i32
fn std.sys.win_filetime_to_timespec(lo: u32, hi: u32) -> (i64, i64)
fn std.sys.win_timestamp_to_filetime_ticks(ns: i64) -> i64
fn std.sys.win_is_symlink_or_junction(attrs: u32, reparse_tag: u32) -> bool
fn std.sys.win_attrs_to_mode(attrs: u32, reparse_tag: u32) -> u16
fn std.sys.win_resolve_alloc_bytes(size: u64, alloc_bytes: u64, attrs: u32, reparse_tag: u32) -> u64
const std.WIN_STAT_VOLUME: u64 = 16
const std.WIN_STAT_ID_HIGH: u64 = 17
fn std.sys.win_stat_number(st: std.sys.CStat) -> std.sys.FileId
fn std.sys.win_pack_cstat(mut st: std.sys.CStat, identity: Option<std.sys.FileId>, mode: u16, nlink: u64, size: u64, alloc_bytes: u64, atime_sec: i64, atime_nsec: i64, mtime_sec: i64, mtime_nsec: i64, ctime_sec: i64, ctime_nsec: i64,)
fn std.sys.win_fill_cstat_from_info(mut st: std.sys.CStat, info: std.sys.WinByHandleFileInfo, identity: Option<std.sys.FileId>, reparse_tag: u32, alloc_bytes: u64, change_time: Option<i64>,)
fn std.sys.win_fill_cstat_from_attrs(mut st: std.sys.CStat, data: std.sys.WinFileAttrData, reparse_tag: u32)
fn std.sys.win_fill_cstat_from_find(mut st: std.sys.CStat, data: std.sys.WinFindDataW, reparse_tag: u32)
struct std.sys.WinDirPackStep { written: u64, next_off: u64, no_space: bool }
fn std.sys.win_pack_dir_info_step(src: [u8], src_off: u64, filled: u64, mut dst: [u8],) -> std.sys.WinDirPackStep
fn std.sys.win_pack_dir_info(src: [u8], filled: u64, mut dst: [u8]) -> u64
fn std.sys.win_decode_reparse_target(buf: [u8], len: u64) -> Option<str>
fn std.sys.win_read_fail_bytes(gle: u32, got: u32) -> Option<u64>
fn std.sys.win_file_id_info(buf: [u8]) -> Option<std.sys.FileId>
enum std.sys.WinFindPathCheck { Ok { trimmed_len: u64 }, Wildcard, RootOrDot }
fn std.sys.win_check_find_fallback_path(units: [u16], len: u64) -> std.sys.WinFindPathCheck
enum std.sys.WinStatFollow { Follow, NoFollow }
enum std.sys.WinFindFallbackOutcome { Accept { tag: u32 }, Fail { code: i32 } }
fn std.sys.win_find_fallback_decision(attrs: u32, reserved0: u32, follow: std.sys.WinStatFollow, trimmed_len: u64, path_len: u64, gle: u32,) -> std.sys.WinFindFallbackOutcome
fn std.sys.win_join_wide_path(base_units: [u16], rel: str) -> Vec<u16>
fn std.sys.win_nt_rel_wide(rel: str) -> Option<Vec<u16>>
const std.sys.WIN_ENABLE_PROCESSED_INPUT: u32 = 0x0001u32
const std.sys.WIN_ENABLE_LINE_INPUT: u32 = 0x0002u32
const std.sys.WIN_ENABLE_ECHO_INPUT: u32 = 0x0004u32
const std.sys.WIN_ENABLE_WINDOW_INPUT: u32 = 0x0008u32
const std.sys.WIN_ENABLE_QUICK_EDIT_MODE: u32 = 0x0040u32
const std.sys.WIN_ENABLE_EXTENDED_FLAGS: u32 = 0x0080u32
const std.sys.WIN_ENABLE_VIRTUAL_TERMINAL_INPUT: u32 = 0x0200u32
const std.sys.WIN_ENABLE_PROCESSED_OUTPUT: u32 = 0x0001u32
const std.sys.WIN_ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004u32
const std.sys.WIN_DISABLE_NEWLINE_AUTO_RETURN: u32 = 0x0008u32
const std.sys.WIN_CP_UTF8: u32 = 65001u32
const std.sys.WIN_KEY_EVENT: u16 = 0x0001u16
const std.sys.WIN_MOUSE_EVENT: u16 = 0x0002u16
const std.sys.WIN_WINDOW_BUFFER_SIZE_EVENT: u16 = 0x0004u16
const std.sys.WIN_MENU_EVENT: u16 = 0x0008u16
const std.sys.WIN_FOCUS_EVENT: u16 = 0x0010u16
struct std.sys.WinConsoleScreenBufferInfo { size_x: i16, size_y: i16, cur_x: i16, cur_y: i16, attrs: u16, win_left: i16, win_top: i16, win_right: i16, win_bottom: i16, max_x: i16, max_y: i16 }
struct std.sys.WinInputRecord { event_type: u16, pad: u16, d0: u32, d1: u32, d2: u32, d3: u32 }
fn std.sys.win32_error_to_errno(err: u32) -> i32
fn std.sys.win_write_handle(h: u64, bytes: [u8]) needs { std.os.Libc } fails { std.os.Errno }
fn std.sys.win_tty_raw_input_mode(orig: u32) -> u32
fn std.sys.enable_vt_fd(fd: i32) -> bool needs { std.os.Libc }
fn std.sys.enable_vt_if_console(fd: i32) -> bool needs { std.os.Libc }
fn std.sys.enable_vt_out() -> bool needs { std.os.Libc }
fn std.sys.win_sleep_ns(ns: u64) needs { std.os.Libc }
fn std.sys.win_zone_offset(t: std.time.Timestamp) -> i64 fails { std.sys.IoError }
enum std.sys.WinConsoleRead { Eof, Data { bytes: u64 } }
fn std.sys.win_decode_console_units(units: [u16], n: u64, mut pending_hi: u16, mut out: std.bytes.Bytes,) -> std.sys.WinConsoleRead fails { std.sys.Utf16Invalid }
const std.sys.WIN_SIO_UDP_CONNRESET: u32 = 0x9800_000Cu32
const std.sys.WIN_INVALID_SOCKET: u64 = 0xFFFF_FFFF_FFFF_FFFFu64
const std.sys.WIN_SOCKET_ERROR: i32 = -1i32
const std.sys.WIN_WSA_SOCKET_FLAGS: u32 = 0x81u32
const std.sys.WIN_NET_IO_MAX: u64 = 0x7FFF_FFFFu64
const std.sys.WSA_POLLERR: i16 = 0x0001i16
const std.sys.WSA_POLLHUP: i16 = 0x0002i16
const std.sys.WSA_POLLNVAL: i16 = 0x0004i16
const std.sys.WSA_POLLWRNORM: i16 = 0x0010i16
const std.sys.WSA_POLLRDNORM: i16 = 0x0100i16
const std.sys.WSA_POLLRDBAND: i16 = 0x0200i16
const std.sys.WSA_POLLIN: i16 = 0x0300i16
struct std.sys.WsaData { version: u16, high_version: u16, max_sockets: u16, max_udp_dg: u16, vendor_info: u64, description: [u8; 257], system_status: [u8; 129] }
fn std.sys.WsaData.zero() -> std.sys.WsaData
struct std.sys.WsaPollFd { sock: u64, events: i16, revents: i16, pad: u32 }
fn std.sys.WsaPollFd.new(sock: u64, events: i16) -> std.sys.WsaPollFd
fn std.sys.wsa_connect_revents_ready(revents: i16) -> bool
fn std.sys.wsa_chunk_len(len: u64) -> i32
fn std.sys.wsa_err_to_errno(wsa: i32) -> i32
fn std.sys.wsa_ensure() fails { std.os.Errno }
fn std.sys.win_net_peer_addr(raw: i32) -> u32 needs { std.os.Libc } fails { std.os.Errno }
const std.sys.WIN_WIDE_SCRATCH_CAP: u64 = 272u64
struct std.sys.WinWideScratch { units: [u16; 272] }
enum std.sys.WinWideStorage { Stack, Heap }
struct std.sys.WinWideEncoded { storage: std.sys.WinWideStorage, len: u64 }
enum std.sys.WinPathError { Empty, EmbeddedNul { at: u64 } }
struct std.sys.Utf16Invalid { at: u64 }
struct std.sys.PathEscape {}
fn std.sys.utf8_to_utf16_nul(s: str) -> Vec<u16>
fn std.sys.utf16_slice_to_utf8(units: [u16]) -> str fails { std.sys.Utf16Invalid }
fn std.sys.utf16_to_utf8(units: Vec<u16>) -> str fails { std.sys.Utf16Invalid }
fn std.sys.utf16_decode_chunk_into(units: [u16], mut pending_hi: u16, mut out: std.bytes.Bytes,) fails { std.sys.Utf16Invalid }
fn std.sys.utf16_decode_finish(pending_hi: u16) fails { std.sys.Utf16Invalid }
fn std.sys.canon_rel_path(path: str) -> str fails { std.sys.PathEscape }
fn std.sys.win_encode_wide_path_into(path: str, mut stk: std.sys.WinWideScratch, mut heap: Vec<u16>,) -> std.sys.WinWideEncoded fails { std.sys.WinPathError }
fn std.sys.win_encode_wide_nul_into(s: str, mut stk: std.sys.WinWideScratch, mut heap: Vec<u16>,) -> std.sys.WinWideEncoded
fn std.sys.to_win32_wide_path(path: str) -> Vec<u16>
const std.sys.WIN_POLL_QUEUE: i32 = 0i32
struct std.sys.WinPollMeta { fd: i32, slot_gen: u32, token: std.sys.Token, interest: std.sys.Interest, is_wake: bool }
fn std.sys.win_wsa_events(interest: std.sys.Interest) -> i16
fn std.sys.win_wsa_event_of(token: std.sys.Token, revents: i16) -> std.sys.PollEvent
fn std.sys.win_poll_timeout_ms(timeout_ns: Option<u64>) -> i32
fn std.sys.win_poll_collect(fds: [std.sys.WsaPollFd], meta: [std.sys.WinPollMeta], cursor: u64, batch_max: u64, mut out: Vec<std.sys.PollEvent>,) -> (u64, bool)
const std.sys.WIN_CTRL_C_EVENT: u32 = 0u32
const std.sys.WIN_CTRL_BREAK_EVENT: u32 = 1u32
const std.sys.WIN_CTRL_CLOSE_EVENT: u32 = 2u32
const std.sys.WIN_CTRL_LOGOFF_EVENT: u32 = 5u32
const std.sys.WIN_CTRL_SHUTDOWN_EVENT: u32 = 6u32
fn std.sys.win_ctrl_to_signal(ctrl_type: u32) -> std.Option<std.sys.Signal>
fn std.sys.win_signal_supported(sig: std.sys.Signal) -> bool
fn std.sys.win_validate_signals(signals: std.Vec<std.sys.Signal>) -> u8 fails { std.sys.IoError }
fn std.sys.win_sig_timeout_ms(timeout_ns: std.Option<u64>) -> u32
fn std.sys.win_mask_watches_int(mask: u8) -> bool
fn std.sys.win_system_trust_roots() -> std.sys.RootSource needs { std.sys.Fs } fails { std.sys.IoError }
struct std.sys.Token { raw: u64 }
const std.sys.WAKE_TOKEN: std.sys.Token = std.sys.Token { raw: 18446744073709551615u64 }
const std.sys.WAKE_CHANNEL_TOKEN: std.sys.Token = std.sys.Token { raw: 18446744073709551360u64 }
enum std.sys.InterestFlag { Readable, Writable, Edge }
struct std.sys.Interest { .. }
fn std.sys.Interest.empty() -> std.sys.Interest
fn std.sys.Interest.of(flag: std.sys.InterestFlag) -> std.sys.Interest
fn std.sys.Interest.with(i: std.sys.Interest, flag: std.sys.InterestFlag) -> std.sys.Interest
fn std.sys.Interest.contains(i: std.sys.Interest, flag: std.sys.InterestFlag) -> bool
fn std.sys.Interest.is_empty(i: std.sys.Interest) -> bool
fn std.sys.Interest.union(a: std.sys.Interest, b: std.sys.Interest) -> std.sys.Interest
fn std.sys.Interest.intersection(a: std.sys.Interest, b: std.sys.Interest) -> std.sys.Interest
enum std.sys.Ready { Readable, Writable, Hangup, Failed }
struct std.sys.ReadySet { .. }
fn std.sys.ReadySet.empty() -> std.sys.ReadySet
fn std.sys.ReadySet.of(flag: std.sys.Ready) -> std.sys.ReadySet
fn std.sys.ReadySet.with(r: std.sys.ReadySet, flag: std.sys.Ready) -> std.sys.ReadySet
fn std.sys.ReadySet.contains(r: std.sys.ReadySet, flag: std.sys.Ready) -> bool
fn std.sys.ReadySet.is_empty(r: std.sys.ReadySet) -> bool
fn std.sys.ReadySet.union(a: std.sys.ReadySet, b: std.sys.ReadySet) -> std.sys.ReadySet
fn std.sys.ReadySet.intersection(a: std.sys.ReadySet, b: std.sys.ReadySet) -> std.sys.ReadySet
struct std.sys.PollEvent { token: std.sys.Token, readable: bool, writable: bool, hangup: bool, error: bool }
struct std.sys.EpollShape { .. }
enum std.sys.LinuxWaitMode { Pwait2, WaitMs }
struct std.sys.PollReg { .. }
struct std.sys.Poller { .. }
struct std.sys.Waker { .. }
const std.sys.MOCK_QUEUE: i32 = -1
const std.sys.CLOSED_QUEUE: i32 = -2
const std.sys.POLL_BATCH: u64 = 64
shareable service std.sys.Poll default std.sys.Poll.Live
fn std.sys.Poll.open() -> std.sys.Poller fails { std.sys.IoError }
fn std.sys.Poll.register(mut p: std.sys.Poller, fd: i32, token: std.sys.Token, interest: std.sys.Interest) fails { std.sys.IoError }
fn std.sys.Poll.modify(mut p: std.sys.Poller, fd: i32, token: std.sys.Token, interest: std.sys.Interest) fails { std.sys.IoError }
fn std.sys.Poll.deregister(mut p: std.sys.Poller, fd: i32) fails { std.sys.IoError }
fn std.sys.Poll.wait(mut p: std.sys.Poller, mut out: std.Vec<std.sys.PollEvent>, timeout_ns: std.Option<u64>) -> u64 fails { std.sys.IoError }
fn std.sys.Poll.close(mut p: std.sys.Poller) fails { std.sys.IoError }
fn std.sys.Poll.batch_capacity() -> u64
fn std.sys.Poll.register_fd(mut p: std.sys.Poller, fd: std.os.BorrowedFd, token: std.sys.Token, interest: std.sys.Interest) needs { std.sys.Poll } fails { std.sys.IoError }
fn std.sys.Poll.modify_fd(mut p: std.sys.Poller, fd: std.os.BorrowedFd, token: std.sys.Token, interest: std.sys.Interest) needs { std.sys.Poll } fails { std.sys.IoError }
fn std.sys.Poll.deregister_fd(mut p: std.sys.Poller, fd: std.os.BorrowedFd) needs { std.sys.Poll } fails { std.sys.IoError }
fn std.sys.Poller.waker(mut p: std.sys.Poller, token: std.sys.Token) -> std.sys.Waker fails { std.sys.IoError }
fn std.sys.Poller.was_interrupted(p: std.sys.Poller) -> bool
fn std.sys.Poller.is_system(p: std.sys.Poller) -> bool
fn std.sys.Waker.wake(w: std.sys.Waker)
fn std.sys.Waker.share(w: std.sys.Waker) -> std.sys.Waker
fn std.sys.Waker.release(move w: std.sys.Waker)
fn std.sys.Waker.token(w: std.sys.Waker) -> std.sys.Token
fn std.sys.Waker.is_closed(w: std.sys.Waker) -> bool
fn std.sys.Waker.signal_count(w: std.sys.Waker) -> u64
layer std.sys.Poll.Live: std.sys.Poll
fn std.sys.is_pwait2_unsupported(errno: i32) -> bool
fn std.sys.darwin_wake_register_change(token: std.sys.Token) -> std.os.Kevent64
fn std.sys.darwin_wake_trigger_change(token: std.sys.Token) -> std.os.Kevent64
fn std.sys.poll_timeout_ms(timeout_ns: std.Option<u64>) -> i32
fn std.sys.poll_timespec(timeout_ns: std.Option<u64>) -> std.Option<std.os.Timespec>
fn std.sys.epoll_flags(interest: std.sys.Interest) -> u32
fn std.sys.epoll_event_of(data: u64, flags: u32) -> std.sys.PollEvent
fn std.sys.kevent_event_of(ev: std.os.Kevent64) -> std.sys.PollEvent
fn std.sys.darwin_add(mut p: std.sys.Poller, fd: i32, token: std.sys.Token, interest: std.sys.Interest) -> i32 needs { std.os.KqueueSys }
fn std.sys.darwin_register(mut p: std.sys.Poller, fd: i32, token: std.sys.Token, interest: std.sys.Interest) -> i32 needs { std.os.KqueueSys }
fn std.sys.darwin_modify_delete_code(del_r: i32, del_w: i32) -> i32
fn std.sys.darwin_modify(mut p: std.sys.Poller, fd: i32, token: std.sys.Token, interest: std.sys.Interest) -> i32 needs { std.os.KqueueSys }
fn std.sys.test_poller() -> std.sys.Poller
layer std.sys.Poll.Test: std.sys.Poll
fn std.sys.test_poll_ready(mut p: std.sys.Poller, fd: i32, ready: std.sys.ReadySet) fails { std.sys.IoError }
fn std.sys.test_poll_registered(p: std.sys.Poller, fd: i32) -> bool
fn std.sys.test_poll_interest(p: std.sys.Poller, fd: i32) -> std.Option<std.sys.Interest>
fn std.sys.test_poll_count(p: std.sys.Poller) -> u64
fn std.sys.test_poll_waits(p: std.sys.Poller) -> u64
fn std.sys.test_poll_last_timeout(p: std.sys.Poller) -> std.Option<u64>
fn std.sys.test_poll_wake_signals(p: std.sys.Poller) -> u64
fn std.sys.test_poll_tag(p: std.sys.Poller) -> std.Option<u64>
fn std.sys.test_poll_set_tag(mut p: std.sys.Poller, tag: u64) fails { std.sys.IoError }
fn std.sys.test_poll_set_interrupted(mut p: std.sys.Poller, interrupted: bool) fails { std.sys.IoError }
struct std.sys.SpawnActions { words: [u64; 12] }
struct std.sys.SpawnAttrs { words: [u64; 48] }
struct std.sys.SigSet { words: [u64; 16] }
struct std.sys.SpawnPid { value: i32 }
struct std.sys.SpawnStatus { value: i32 }
struct std.sys.WaitSigInfo { signo: i32, errno_val: i32, code: i32, word3: i32, word4: i32, word5: i32, word6: i32, word7: i32, tail: [u64; 12] }
fn std.sys.WaitSigInfo.zero() -> std.sys.WaitSigInfo
struct std.sys.WaitIdInfo { pid: i32, exit: std.sys.Exit }
struct std.sys.PipePair { read: i32, write: i32 }
enum std.sys.PipeEnd { Open { raw: i32 }, Closed }
struct std.sys.PipeEnds { read: std.sys.PipeEnd, write: std.sys.PipeEnd }
const std.sys.READ_CHUNK: u64 = 8192
const std.sys.MAX_CAPTURE_BYTES: u64 = 134217728u64
const std.sys.MAX_WIDTH: u64 = 16
type std.sys.Width = u64 where self >= 1
const std.sys.SIGKILL: i32 = 9
const std.sys.SIGPIPE: i32 = 13
const std.sys.SIG_IGN: u64 = 1
const std.sys.PID_MAX: u64 = 2147483647
const std.sys.BATCH_GUARD_BITS: u64 = 16387
const std.sys.BATCH_GUARD_BEAT_US: i32 = 50000
const std.sys.SIG_BLOCK: i32 = if std.os.linux() { 0 } else { 1 }
const std.sys.SIG_SETMASK: i32 = if std.os.linux() { 2 } else { 3 }
const std.sys.SPAWN_SETPGROUP: i16 = 2
const std.sys.SPAWN_SETSIGDEF: i16 = 4
const std.sys.SPAWN_SETSIGMASK: i16 = 8
const std.sys.SPAWN_SETSID: i16 = if std.os.linux() { 128 } else { 1024 }
const std.sys.WNOHANG: i32 = 1
const std.sys.P_ALL: i32 = 0
const std.sys.P_PID: i32 = 1
const std.sys.P_PGID: i32 = 2
const std.sys.WEXITED: i32 = 4
const std.sys.WNOWAIT: i32 = if std.os.linux() { 16777216 } else { 32 }
const std.sys.CLD_EXITED: i32 = 1
const std.sys.CLD_KILLED: i32 = 2
const std.sys.CLD_DUMPED: i32 = 3
const std.sys.REAP_SLICE_US: i32 = 10000
const std.sys.MODE_FILE: u16 = 420
shareable extern service std.sys.ProcSys
fn std.sys.ProcSys.wait(pid: i32, mut status: std.sys.SpawnStatus, options: i32) -> i32 fails { std.os.Errno } = "waitpid"
fn std.sys.ProcSys.actions_init(mut actions: std.sys.SpawnActions) -> i32 = "posix_spawn_file_actions_init"
fn std.sys.ProcSys.actions_destroy(mut actions: std.sys.SpawnActions) -> i32 = "posix_spawn_file_actions_destroy"
fn std.sys.ProcSys.actions_open(mut actions: std.sys.SpawnActions, fd: i32, path: str, flags: i32, mode: u16) -> i32 = "posix_spawn_file_actions_addopen"
fn std.sys.ProcSys.actions_dup(mut actions: std.sys.SpawnActions, from: i32, to: i32) -> i32 = "posix_spawn_file_actions_adddup2"
fn std.sys.ProcSys.actions_dir(mut actions: std.sys.SpawnActions, path: str) -> i32 fails { std.os.Errno } = "posix_spawn_file_actions_addchdir_np"
fn std.sys.ProcSys.pipe(mut fds: std.sys.PipePair) -> i32 fails { std.os.Errno } = "pipe"
fn std.sys.ProcSys.pipe2(mut fds: std.sys.PipePair, flags: i32) -> i32 fails { std.os.Errno } = "pipe2"
fn std.sys.ProcSys.kill(pid: i32, sig: i32) -> i32 = "kill"
fn std.sys.ProcSys.send_signal(pid: i32, sig: i32) -> i32 fails { std.os.Errno } = "kill"
fn std.sys.ProcSys.signal(sig: i32, handler: u64) -> u64 = "signal"
fn std.sys.ProcSys.darwin_sigaction(sig: i32, act: Option<std.os.DarwinSigaction>, mut old: std.os.DarwinSigaction) -> i32 fails { std.os.Errno } = "sigaction"
fn std.sys.ProcSys.linux_sigaction(sig: i32, act: Option<std.os.LinuxSigaction>, mut old: std.os.LinuxSigaction) -> i32 fails { std.os.Errno } = "sigaction"
fn std.sys.ProcSys._exit(status: i32) = "_exit"
fn std.sys.ProcSys.spawn_attrs(mut pid: std.sys.SpawnPid, path: str, actions: Option<std.sys.SpawnActions>, attrs: Option<std.sys.SpawnAttrs>, argv: Vec<str>, envp: Vec<str>) -> i32 fails { std.os.Errno } = "posix_spawnp"
fn std.sys.ProcSys.execve(path: str, argv: Vec<str>, envp: Vec<str>) -> i32 fails { std.os.Errno } = "execve"
fn std.sys.ProcSys.attrs_init(mut attrs: std.sys.SpawnAttrs) -> i32 = "posix_spawnattr_init"
fn std.sys.ProcSys.attrs_destroy(mut attrs: std.sys.SpawnAttrs) -> i32 = "posix_spawnattr_destroy"
fn std.sys.ProcSys.attrs_flags(mut attrs: std.sys.SpawnAttrs, flags: i16) -> i32 = "posix_spawnattr_setflags"
fn std.sys.ProcSys.attrs_pgroup(mut attrs: std.sys.SpawnAttrs, pgroup: i32) -> i32 = "posix_spawnattr_setpgroup"
fn std.sys.ProcSys.attrs_sigmask(mut attrs: std.sys.SpawnAttrs, mut mask: std.sys.SigSet) -> i32 = "posix_spawnattr_setsigmask"
fn std.sys.ProcSys.attrs_sigdefault(mut attrs: std.sys.SpawnAttrs, mut set: std.sys.SigSet) -> i32 = "posix_spawnattr_setsigdefault"
fn std.sys.ProcSys.sigmask(how: i32, mut set: std.sys.SigSet, mut old: std.sys.SigSet) -> i32 = "sigprocmask"
fn std.sys.ProcSys.sigpending(mut set: std.sys.SigSet) -> i32 = "sigpending"
fn std.sys.ProcSys.waitid(idtype: i32, id: u32, mut info: std.sys.WaitSigInfo, options: i32) -> i32 fails { std.os.Errno } = "waitid"
fn std.sys.decode_waitid_siginfo(linux: bool, info: std.sys.WaitSigInfo) -> Option<std.sys.WaitIdInfo>
fn std.sys.wait_no_reap(idtype: i32, id: i32, nohang: bool) -> Option<std.sys.WaitIdInfo> needs { std.sys.ProcSys } fails { std.sys.IoError }
fn std.sys.peek_child_exit(pid: i32) -> Option<std.sys.Exit> needs { std.sys.ProcSys } fails { std.sys.IoError }
enum std.sys.ChildPhase { Built, Spawned { pid: std.sys.SpawnPid }, Reaped { exit: std.sys.Exit, pgid: std.Option<i32> } }
struct std.sys.RunBudget { started: u64, limit_ns: u64 }
struct std.sys.Child { actions: std.sys.SpawnActions, actions_live: bool = false, out: std.sys.PipeEnds, err: std.sys.PipeEnds, phase: std.sys.ChildPhase, budget: std.sys.RunBudget, spent: bool = false, grouped: bool = false }
struct std.sys.BatchSlot { index: u64, child: std.sys.Child, out: Vec<u8>, err: Vec<u8> }
fn std.sys.Process.run(cmd: std.sys.Command) -> std.sys.Output from {} needs { std.sys.Process } fails { std.sys.IoError, std.sys.Nonzero }
layer std.sys.SystemProcess: std.sys.Process
layer std.sys.Process.Test: std.sys.Process
struct std.sys.BatchProgress { total: u64, completed: u64, failed: u64, last_index: u64, stopped_early: bool, order: Vec<u64> }
fn std.sys.batch_progress() -> std.sys.BatchProgress
fn std.sys.run_prepared_batch(cmds: Vec<std.sys.Command>, width: u64, launch: (std.sys.Command, std.sys.SigSet) -> Result<std.sys.Child, std.sys.IoError>,) -> Vec<std.sys.BytesOutput> needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.run_batch(cmds: Vec<std.sys.Command>, width: u64) -> Vec<std.sys.Output> needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.run_bytes_batch(cmds: Vec<std.sys.RawCommand>, width: u64) -> Vec<std.sys.BytesOutput> needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.run_capture_batch(window: Vec<std.sys.Command>, width: u64) -> Vec<std.sys.BytesOutput> needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.exec_replace(path: str, argv: Vec<str>, env: std.sys.EnvMap) needs { std.sys.ProcSys } fails { std.os.Errno }
fn std.sys.slot_spawn_error(err: std.sys.IoError) -> std.sys.IoError
fn std.sys.run_batch_each(cmds: Vec<std.sys.Command>, width: u64, mut out: Vec<std.sys.Output>, mut progress: std.sys.BatchProgress, on_done: (std.sys.BatchProgress, std.sys.Output) -> bool,) -> Option<std.sys.IoError> needs { std.sys.Process }
fn std.sys.run_argvs(argvs: Vec<Vec<str>>, width: u64) -> Vec<std.sys.Output> needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.argv_command(argv: Vec<str>) -> std.sys.Command
fn std.sys.default_width() -> std.sys.Width needs { std.os.Libc }
fn std.sys.width(n: u64) -> std.sys.Width
enum std.sys.WhichMode { BinaryOnly, AllowScripts }
fn std.sys.which_for(flavor: std.path.PathFlavor, prog: str, mode: std.sys.WhichMode) -> Option<str> needs { std.sys.Env, std.sys.Fs }
fn std.sys.which(prog: str, mode: std.sys.WhichMode) -> Option<str> needs { std.sys.Env, std.sys.Fs }
fn std.sys.shell_command_for(flavor: std.path.PathFlavor, script: str) -> std.sys.Command needs { std.sys.Env }
fn std.sys.shell_command(script: str) -> std.sys.Command needs { std.sys.Env }
fn std.sys.raw_shell_command_for(flavor: std.path.PathFlavor, script: [u8]) -> std.sys.RawCommand needs { std.sys.Env } fails { std.sys.IoError }
struct std.sys.PipeChild { .. }
fn std.sys.spawn_stdin(cmd: std.sys.Command) -> std.sys.PipeChild needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.PipeChild.close(move c: std.sys.PipeChild) -> std.sys.Output needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.PipeChild.close_exit(move c: std.sys.PipeChild) -> std.sys.Exit needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.PipeChild.abort(move c: std.sys.PipeChild) needs { std.sys.Process }
fn std.sys.spawn_stdin_raw(cmd: std.sys.RawCommand, opts: std.sys.SpawnOptions) -> std.sys.PipeChild needs { std.sys.Process } fails { std.sys.IoError }
struct std.sys.IoChild { .. }
fn std.sys.SpawnOptions.piped() -> std.sys.SpawnOptions
fn std.sys.spawn_io(cmd: std.sys.Command, options: std.sys.SpawnOptions) -> std.sys.IoChild needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.IoChild.pid(c: std.sys.IoChild) -> u32
fn std.sys.IoChild.write_all(mut c: std.sys.IoChild, bytes: [u8]) fails { std.sys.IoError }
fn std.sys.IoChild.write_some(mut c: std.sys.IoChild, bytes: [u8]) -> u64 fails { std.sys.IoError }
fn std.sys.IoChild.close_stdin(mut c: std.sys.IoChild) needs { std.sys.Process }
fn std.sys.IoChild.read_stdout_some(mut c: std.sys.IoChild, mut into: std.bytes.Bytes) -> u64 fails { std.sys.IoError }
fn std.sys.IoChild.read_stdout_within(mut c: std.sys.IoChild, mut into: std.bytes.Bytes, timeout_ns: u64) -> u64 fails { std.sys.IoError }
fn std.sys.IoChild.read_stderr_some(mut c: std.sys.IoChild, mut into: std.bytes.Bytes) -> u64 fails { std.sys.IoError }
fn std.sys.IoChild.read_stderr_within(mut c: std.sys.IoChild, mut into: std.bytes.Bytes, timeout_ns: u64) -> u64 fails { std.sys.IoError }
fn std.sys.IoChild.try_wait(mut c: std.sys.IoChild) -> std.Option<std.sys.Exit> fails { std.sys.IoError }
fn std.sys.IoChild.wait_within(mut c: std.sys.IoChild, timeout_ns: u64) -> std.Option<std.sys.Exit> fails { std.sys.IoError }
fn std.sys.IoChild.close(move c: std.sys.IoChild) -> std.sys.Output needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.IoChild.close_exit(move c: std.sys.IoChild) -> std.sys.Exit needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.IoChild.wait(move c: std.sys.IoChild) -> std.sys.Exit needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.IoChild.abort(move c: std.sys.IoChild) needs { std.sys.Process }
struct std.sys.IoDetachError { child: std.sys.IoChild, error: std.sys.IoError }
fn std.sys.IoChild.detach(move c: std.sys.IoChild) -> std.Result<u32, std.sys.IoDetachError> needs { std.sys.Process }
fn std.sys.IoChild.abort_if_cancelled(move c: std.sys.IoChild) -> std.Option<std.sys.IoChild> needs { std.sys.Process }
fn std.sys.decode_utf8_lossy(bytes: std.Vec<u8>) -> str
fn std.sys.read_raw(raw: i32, mut buf: [u8]) -> u64 needs { std.os.Libc } fails { std.os.Errno }
fn std.sys.wait_exit(bits: i32) -> std.sys.Exit
fn std.sys.close_raw(raw: i32) needs { std.os.Libc }
fn std.sys.PipeChild.pid(c: std.sys.PipeChild) -> u32
fn std.sys.PipeChild.write_all(mut c: std.sys.PipeChild, bytes: [u8]) needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.PipeChild.read_some(mut c: std.sys.PipeChild, mut into: std.bytes.Bytes) -> u64 needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.PipeChild.read_within(mut c: std.sys.PipeChild, mut into: std.bytes.Bytes, timeout_ns: u64) -> u64 needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.PipeChild.read_stderr_some(mut c: std.sys.PipeChild, mut into: std.bytes.Bytes) -> u64 needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.PipeChild.close_stdin(mut c: std.sys.PipeChild) needs { std.sys.Process }
linear struct std.sys.ReadPipeChild { .. }
fn std.sys.spawn_stdout_raw(cmd: std.sys.RawCommand, opts: std.sys.SpawnOptions) -> std.sys.ReadPipeChild needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.ReadPipeChild.read_some(mut c: std.sys.ReadPipeChild, mut into: std.bytes.Bytes) -> u64 needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.ReadPipeChild.close(move c: std.sys.ReadPipeChild) -> std.sys.Exit needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.ReadPipeChild.abort(move c: std.sys.ReadPipeChild) needs { std.sys.Process }
fn std.sys.run_raw_inherit(cmd: std.sys.RawCommand, opts: std.sys.SpawnOptions) -> std.sys.Exit needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.actions_dir(mut actions: std.sys.SpawnActions, path: str) -> i32 needs { std.sys.ProcSys }
struct std.sys.BytesOutput { status: std.sys.Exit, stdout: Vec<u8>, stderr: Vec<u8> = Vec.new(), truncated: bool = false, timed_out: bool = false, elapsed_ms: u64 = 0, spawn: Option<std.sys.IoError> = Option.None }
fn std.sys.run_bytes(cmd: std.sys.Command, limit: u64) -> std.sys.BytesOutput needs { std.sys.Process } fails { std.sys.IoError }
fn std.sys.close_on_exec(raw: i32) needs { std.os.Libc } fails { std.os.Errno }
fn std.sys.inherited_env() -> Vec<str> needs { std.sys.ProcSys }
fn std.sys.ReadPipeChild.pid(c: std.sys.ReadPipeChild) -> u32
fn std.sys.read_fd_within(fd: i32, program: str, mut into: std.bytes.Bytes, timeout_ns: u64, eio_is_eof: bool,) -> u64 needs { std.os.Libc } fails { std.sys.IoError }
fn std.sys.ReadPipeChild.read_within(mut c: std.sys.ReadPipeChild, mut into: std.bytes.Bytes, timeout_ns: u64) -> u64 needs { std.sys.Process } fails { std.sys.IoError }
enum std.sys.ShError { EmptyCommand, UnclosedQuote { at: u64 }, UnsupportedEscape { at: u64 }, ShellMetachar { at: u64, byte: u8 }, EmbeddedNul { arg: u64 } }
struct std.sys.ShBuilder { .. }
trait std.sys.ToShArg
fn std.sys.ToShArg.write_sh_arg(v: Self, mut b: std.sys.ShBuilder)
fn std.sys.ShBuilder.begin(holes: u64, static_bytes: u64) -> std.sys.ShBuilder
fn std.sys.ShBuilder.lit(mut b: std.sys.ShBuilder, s: str)
fn std.sys.ShBuilder.push_str_arg(mut b: std.sys.ShBuilder, s: str)
fn std.sys.ShBuilder.val<T: std.sys.ToShArg>(mut b: std.sys.ShBuilder, v: T)
fn std.sys.ShBuilder.finish(move b: std.sys.ShBuilder) -> std.sys.Command fails { std.sys.ShError }
impl std.sys.ToShArg for str
impl std.sys.ToShArg for bool
impl std.sys.ToShArg for u8
impl std.sys.ToShArg for u16
impl std.sys.ToShArg for u32
impl std.sys.ToShArg for u64
impl std.sys.ToShArg for i8
impl std.sys.ToShArg for i16
impl std.sys.ToShArg for i32
impl std.sys.ToShArg for i64
linear struct std.SharedReadMap { .. }
fn std.SharedReadMap.empty() -> std.SharedReadMap
fn std.SharedReadMap.from_bytes(move mem: std.bytes.Bytes) -> std.SharedReadMap
fn std.SharedReadMap.from_vec(bytes: Vec<u8>) -> std.SharedReadMap
fn std.SharedReadMap.is_live(m: std.SharedReadMap) -> bool
fn std.SharedReadMap.len(m: std.SharedReadMap) -> u64
fn std.SharedReadMap.load_u32_le(m: std.SharedReadMap, offset: u64) -> u32
fn std.SharedReadMap.load_u64_le(m: std.SharedReadMap, offset: u64) -> u64
fn std.SharedReadMap.copy_out(m: std.SharedReadMap, offset: u64, mut dst: [u8]) -> u64
fn std.SharedReadMap.close(move m: std.SharedReadMap) fails { std.os.Errno }
linear struct std.SharedReadWriteMap { .. }
struct std.SharedRwHandle { .. }
linear struct std.SharedRwPin { .. }
fn std.SharedReadWriteMap.empty() -> std.SharedReadWriteMap
fn std.SharedReadWriteMap.is_live(m: std.SharedReadWriteMap) -> bool
fn std.SharedReadWriteMap.len(m: std.SharedReadWriteMap) -> u64
fn std.SharedReadWriteMap.load_u32_le(m: std.SharedReadWriteMap, offset: u64) -> u32
fn std.SharedReadWriteMap.copy_out(m: std.SharedReadWriteMap, offset: u64, mut dst: [u8]) -> u64
fn std.SharedReadWriteMap.handle(m: std.SharedReadWriteMap) -> std.SharedRwHandle
fn std.SharedReadWriteMap.close(move m: std.SharedReadWriteMap) fails { std.os.Errno }
fn std.SharedRwHandle.empty() -> std.SharedRwHandle
fn std.SharedRwHandle.try_pin(h: std.SharedRwHandle) -> Option<std.SharedRwPin>
fn std.SharedRwHandle.is_open(h: std.SharedRwHandle) -> bool
fn std.SharedRwPin.len(p: std.SharedRwPin) -> u64
fn std.SharedRwPin.load_u16_le(p: std.SharedRwPin, offset: u64) -> u16
fn std.SharedRwPin.load_u32_le(p: std.SharedRwPin, offset: u64) -> u32
fn std.SharedRwPin.load_u64_le(p: std.SharedRwPin, offset: u64) -> u64
fn std.SharedRwPin.store_u16_le(p: std.SharedRwPin, offset: u64, value: u16) -> bool
fn std.SharedRwPin.store_u32_le(p: std.SharedRwPin, offset: u64, value: u32) -> bool
fn std.SharedRwPin.store_u64_le(p: std.SharedRwPin, offset: u64, value: u64) -> bool
fn std.SharedRwPin.zero(p: std.SharedRwPin, offset: u64, n: u64) -> bool
fn std.SharedRwPin.copy_out(p: std.SharedRwPin, offset: u64, mut dst: [u8]) -> u64
fn std.SharedRwPin.fence_release(_p: std.SharedRwPin)
fn std.SharedRwPin.fence_seq_cst(_p: std.SharedRwPin)
fn std.SharedRwPin.release(move p: std.SharedRwPin)
enum std.sys.Signal { Int, Term, Hup, Quit, Usr1, Usr2 }
const std.sys.WATCHED_SIGNALS: [std.sys.Signal; 6]
fn std.sys.Signal.number(s: std.sys.Signal) -> i32
fn std.sys.Signal.from_number(n: i32) -> std.Option<std.sys.Signal>
fn std.sys.Signal.mask_bit(s: std.sys.Signal) -> u8
linear struct std.sys.SignalWatcher { .. }
service std.sys.Signals default std.sys.Signals.Live
fn std.sys.Signals.open(signals: std.Vec<std.sys.Signal>) -> std.sys.SignalWatcher fails { std.sys.IoError }
fn std.sys.Signals.poll_fd(w: view std.sys.SignalWatcher) -> std.Option<std.os.BorrowedFd> from { w }
fn std.sys.Signals.try_recv(w: std.sys.SignalWatcher) -> std.Option<std.sys.Signal> fails { std.sys.IoError }
fn std.sys.Signals.wait(w: std.sys.SignalWatcher, timeout_ns: std.Option<u64>) -> std.Option<std.sys.Signal> fails { std.sys.IoError }
fn std.sys.Signals.close(move w: std.sys.SignalWatcher) fails { std.sys.IoError }
fn std.sys.SignalWatcher.close(move w: std.sys.SignalWatcher) needs { std.sys.Signals } fails { std.sys.IoError }
linear struct std.sys.WatchedSpawn { sigdef: u64, unblock: u64, .. }
fn std.sys.WatchedSpawn.hold() -> std.sys.WatchedSpawn
fn std.sys.WatchedSpawn.release(move held: std.sys.WatchedSpawn)
linear struct std.sys.SigpipeGuard { .. }
fn std.sys.SigpipeGuard.owned(g: std.sys.SigpipeGuard) -> bool
layer std.sys.Signals.Live: std.sys.Signals needs { std.sys.Process }
fn std.sys.ignore_sigpipe_scoped() -> std.sys.SigpipeGuard needs { std.sys.Process } fails { std.os.Errno }
fn std.sys.SigpipeGuard.restore(move g: std.sys.SigpipeGuard) needs { std.sys.Process }
fn std.sys.SigpipeGuard.reraise(move g: std.sys.SigpipeGuard) needs { std.sys.Process }
service std.sys.Signals.TestControl
fn std.sys.Signals.TestControl.inject(sig: std.sys.Signal)
fn std.sys.Signals.TestControl.open_count() -> u64
fn std.sys.Signals.TestControl.is_watching(sig: std.sys.Signal) -> bool
layer std.sys.Signals.Test: std.sys.Signals, std.sys.Signals.TestControl
fn std.sys.Signals.Test.inject(sig: std.sys.Signal) needs { std.sys.Signals.TestControl }
fn std.sys.Signals.Test.open_count() -> u64 needs { std.sys.Signals.TestControl }
fn std.sys.Signals.Test.is_watching(sig: std.sys.Signal) -> bool needs { std.sys.Signals.TestControl }
enum std.sys.SocketAddr { V4 { ip: std.sys.Ipv4Addr, port: u16 }, V6 { ip: std.sys.Ipv6Addr, port: u16, scope_id: u32 = 0 } }
fn std.sys.SocketAddr.v4(ip: std.sys.Ipv4Addr, port: u16) -> std.sys.SocketAddr
fn std.sys.SocketAddr.v6(ip: std.sys.Ipv6Addr, port: u16) -> std.sys.SocketAddr
fn std.sys.SocketAddr.v6_scoped(ip: std.sys.Ipv6Addr, port: u16, scope_id: u32) -> std.sys.SocketAddr
fn std.sys.SocketAddr.from_ip(ip: std.sys.IpAddr, port: u16) -> std.sys.SocketAddr
fn std.sys.SocketAddr.localhost(port: u16) -> std.sys.SocketAddr
fn std.sys.SocketAddr.localhost_v6(port: u16) -> std.sys.SocketAddr
fn std.sys.SocketAddr.unspecified(port: u16) -> std.sys.SocketAddr
fn std.sys.SocketAddr.unspecified_v6(port: u16) -> std.sys.SocketAddr
fn std.sys.SocketAddr.family(a: std.sys.SocketAddr) -> std.sys.IpFamily
fn std.sys.SocketAddr.ip(a: std.sys.SocketAddr) -> std.sys.IpAddr
fn std.sys.SocketAddr.port(a: std.sys.SocketAddr) -> u16
fn std.sys.SocketAddr.scope_id(a: std.sys.SocketAddr) -> u32
fn std.sys.SocketAddr.is_v4(a: std.sys.SocketAddr) -> bool
fn std.sys.SocketAddr.is_v6(a: std.sys.SocketAddr) -> bool
fn std.sys.SocketAddr.with_port(a: std.sys.SocketAddr, port: u16) -> std.sys.SocketAddr
fn std.sys.SocketAddr.parse_bytes(bs: [u8]) -> std.sys.SocketAddr fails { std.Malformed }
fn std.sys.SocketAddr.parse(s: str) -> std.sys.SocketAddr fails { std.Malformed }
fn std.sys.SocketAddr.text(a: std.sys.SocketAddr) -> str
impl std.Show for std.sys.SocketAddr
fn std.sys.SocketAddr.parse_ip(ip: str, port: u16) -> std.sys.SocketAddr fails { std.Malformed }
fn std.sys.SocketAddr.from_dns(hosts: Vec<str>, port: u16) -> Vec<std.sys.SocketAddr> fails { std.Malformed }
const std.sys.TELEMETRY_DEFAULT_PERIOD_US: u64 = 100_000
const std.sys.TELEMETRY_MAX_CPUS: u64 = 256
const std.sys.TELEMETRY_MEM_PRESSURE_BP: u32 = 1000
const std.sys.TELEMETRY_READ_MAX: u64 = 4096
struct std.sys.TelemetrySnapshot { now_ns: u64 = 0, logical_cpus: u32 = 1, perf_cpus: u32 = 0, quota_us: u64 = 0, period_us: u64 = 100_000, nr_periods: u64 = 0, nr_throttled: u64 = 0, throttled_us: u64 = 0, psi_some_avg10_bp: u32 = 0, pids_max: u64 = 0, pids_current: u64 = 0, proc_cpu_ns: u64 = 0, cpu_total_ticks: u64 = 0, cpu_steal_ticks: u64 = 0, cpu_steal_pm: u32 = 0, mem_pressure_high: bool = false, jobserver_ceiling: u32 = 0 }
service std.sys.HostTelemetry default std.sys.HostTelemetry.Live
fn std.sys.HostTelemetry.sample() -> std.sys.TelemetrySnapshot
layer std.sys.HostTelemetry.Live: std.sys.HostTelemetry needs { std.os.Libc }
fn std.sys.telemetry_ratio_lt(a: u64, b: u64, c: u64, d: u64) -> bool
fn std.sys.telemetry_mul_div(a: u64, b: u64, c: u64) -> u64
fn std.sys.telemetry_sub_sat(a: u64, b: u64) -> u64
fn std.sys.telemetry_is_blank(b: u8) -> bool
fn std.sys.telemetry_skip_spaces(s: str, at: u64) -> u64
fn std.sys.telemetry_skip_blank(s: str, at: u64) -> u64
fn std.sys.telemetry_rest_blank(s: str, at: u64) -> bool
fn std.sys.telemetry_line_end(s: str, at: u64) -> u64
fn std.sys.telemetry_next_line(s: str, at: u64) -> u64
fn std.sys.telemetry_word_at(s: str, at: u64, word: str) -> bool
fn std.sys.telemetry_prefix_at(s: str, at: u64, key: str) -> bool
fn std.sys.telemetry_scan_u64(s: str, at: u64) -> (u64, u64, bool)
fn std.sys.parse_cgroup_cpu_max(s: str) -> (u64, u64)
fn std.sys.parse_cgroup_stat_field(s: str, key: str) -> u64
fn std.sys.parse_cgroup_cpu_stat(s: str) -> (u64, u64)
fn std.sys.parse_cgroup_u64(s: str) -> u64
fn std.sys.parse_cgroup_pids_max(s: str) -> u64
fn std.sys.telemetry_psi_value_bp(s: str, at: u64, end: u64) -> u32
fn std.sys.parse_psi_some_avg10_bp(s: str) -> u32
fn std.sys.parse_proc_stat_cpu_totals(s: str) -> (u64, u64)
fn std.sys.steal_permille(prev_total: u64, prev_steal: u64, total: u64, steal: u64) -> u32
fn std.sys.TelemetrySnapshot.set_steal_since(mut cur: std.sys.TelemetrySnapshot, prev: std.sys.TelemetrySnapshot)
fn std.sys.effective_entitlement(snap: std.sys.TelemetrySnapshot) -> (u32, u32)
fn std.sys.pids_carrier_bound(pids_max: u64, pids_current: u64) -> u64
fn std.sys.hard_carrier_cap(logical_cpus: u32, rlimit_nproc: u64, pids_max: u64, pids_current: u64) -> u32
fn std.sys.pool_carrier_limit() -> u64 needs { std.os.Libc }
fn std.sys.telemetry_read_small(path: str) -> str needs { std.os.Libc }
fn std.sys.telemetry_cgroup_dir() -> str needs { std.os.Libc }
fn std.sys.telemetry_last_slash(s: str, end: u64) -> u64
fn std.sys.telemetry_sample_linux(mut snap: std.sys.TelemetrySnapshot) needs { std.os.Libc }
fn std.sys.telemetry_sample_host() -> std.sys.TelemetrySnapshot needs { std.os.Libc }
shareable service std.sys.Threads default Threads.Live
layer std.sys.Threads.Live: Threads
layer std.sys.Threads.Denied: Threads
struct std.sys.ThreadId { .. }
struct std.sys.Thread.Options { name: std.Option<str> = .None, stack_bytes: std.Option<u64> = .None }
struct std.sys.Thread.SpawnError<A> { arg: A, error: std.sys.IoError }
linear struct std.sys.Thread<T> { .. }
fn std.sys.Thread.spawn<A: ?Discard + std.Portable, T: ?Discard + std.Portable>(move arg: A, options: Thread.Options = Thread.Options {}, entry: (move A) -> T,) -> std.Result<Thread<T>, Thread.SpawnError<A>> needs { Threads }
fn std.sys.Thread.join<T: ?Discard + std.Portable>(move t: Thread<T>) -> T
fn std.sys.Thread.id<T: ?Discard + std.Portable>(t: Thread<T>) -> ThreadId
fn std.sys.Thread.is_finished<T: ?Discard + std.Portable>(t: Thread<T>) -> bool
const std.sys.TIMER_SLOTS: u64 = 4294967294u64
const std.sys.TIMER_TOKEN_TAG: u64 = 0xffff_fffe_0000_0000u64
struct std.sys.TimerHeap { .. }
fn std.sys.TimerHeap.new() -> std.sys.TimerHeap
fn std.sys.TimerHeap.set(mut h: std.sys.TimerHeap, slot: u64, due: Option<u64>) requires slot < std.sys.TIMER_SLOTS
fn std.sys.TimerHeap.next(h: std.sys.TimerHeap) -> Option<u64>
fn std.sys.TimerHeap.due_of(h: std.sys.TimerHeap, slot: u64) -> Option<u64>
fn std.sys.TimerHeap.take_fired(mut h: std.sys.TimerHeap, slot: u64) -> bool
fn std.sys.TimerHeap.len(h: std.sys.TimerHeap) -> u64
fn std.sys.TimerHeap.pop_due(mut h: std.sys.TimerHeap, now: u64) -> Option<u64>
fn std.sys.timer_before(a: TimerEntry, b: TimerEntry) -> bool
fn std.sys.timer_sift_up(mut h: std.sys.TimerHeap, from: u64)
fn std.sys.timer_sift_down(mut h: std.sys.TimerHeap, from: u64)
fn std.sys.timer_token(slot: u64) -> std.sys.Token requires slot < std.sys.TIMER_SLOTS
fn std.sys.Token.timer_slot(t: std.sys.Token) -> Option<u64>
fn std.sys.Poll.wait_timers(mut p: std.sys.Poller, mut timers: std.sys.TimerHeap, mut out: Vec<std.sys.PollEvent>, timeout_ns: Option<u64>) -> u64 needs { std.sys.Poll, std.sys.Clock } fails { std.sys.IoError }
enum std.sys.RootSource { Pem { bytes: std.bytes.Bytes }, Der { certs: Vec<Vec<u8>>, ca_only: bool = false, denied: Vec<Vec<u8>> = [] } }
impl std.Eq for std.sys.RootSource
shareable service std.sys.TlsRoots default std.sys.TlsRoots.Live
fn std.sys.TlsRoots.system_roots() -> std.sys.RootSource fails { std.sys.IoError }
layer std.sys.TlsRoots.Live: std.sys.TlsRoots
service std.sys.Unix default std.sys.Unix.Live
fn std.sys.Unix.listen(path: str, backlog: i32) -> std.os.Fd from {} fails { std.sys.IoError }
fn std.sys.Unix.listen_with_mode(path: str, backlog: i32, mode: u32) -> std.os.Fd from {} fails { std.sys.IoError }
fn std.sys.Unix.connect(path: str) -> std.os.Fd from {} fails { std.sys.IoError }
fn std.sys.Unix.accept(listener: std.os.Fd) -> std.os.Fd from {} fails { std.sys.IoError }
fn std.sys.Unix.pair() -> (std.os.Fd, std.os.Fd) from {} fails { std.sys.IoError }
fn std.sys.Unix.pair_nonblocking() -> (std.os.Fd, std.os.Fd) from {} fails { std.sys.IoError }
fn std.sys.Unix.peer(fd: std.os.Fd) -> std.os.UnixPeer fails { std.sys.IoError }
layer std.sys.Unix.Live: std.sys.Unix
const std.sys.URING_CQE_F_BUFFER: u32 = 0x1u32
const std.sys.URING_CQE_F_MORE: u32 = 0x2u32
const std.sys.URING_PBUF_BYTES: u64 = 16_384u64
const std.sys.URING_USER_DATA_MAX: u64 = 0x1fff_ffff_ffff_ffffu64
struct std.sys.UringCqe { ok: bool = false, user_data: u64 = 0, res: i32 = 0, flags: u32 = 0, has_send_buf: bool = false }
enum std.sys.UringSendPush { Queued, Empty { buf: std.bytes.Bytes }, Full { buf: std.bytes.Bytes } }
struct std.sys.UringWake { .. }
fn std.sys.UringWake.open(listener: std.sys.NativeSocketFd) -> std.Option<std.sys.UringWake> needs { std.sys.Net }
fn std.sys.UringWake.signal(w: std.sys.UringWake)
fn std.sys.UringWake.drain(w: std.sys.UringWake)
fn std.sys.UringWake.close(move w: std.sys.UringWake)
linear struct std.sys.Uring { .. }
fn std.sys.Uring.open(listener: std.sys.NativeSocketFd) -> std.Option<std.sys.Uring> needs { std.sys.Net }
fn std.sys.Uring.try_close(move u: std.sys.Uring) -> std.Result<(), std.sys.Uring>
fn std.sys.Uring.close(move u: std.sys.Uring)
fn std.sys.Uring.shutdown_rd(u: std.sys.Uring, fd: std.sys.NativeSocketFd) needs { std.sys.Net }
fn std.sys.Uring.shutdown_rdwr(u: std.sys.Uring, fd: std.sys.NativeSocketFd) needs { std.sys.Net }
fn std.sys.Uring.tune_tcp(u: std.sys.Uring, fd: std.sys.NativeSocketFd) needs { std.sys.Net }
fn std.sys.Uring.push_accept(mut u: std.sys.Uring, listen_fd: std.sys.NativeSocketFd, user_data: u64) -> bool needs { std.sys.Net }
fn std.sys.Uring.push_poll_mshot(mut u: std.sys.Uring, fd: std.sys.NativeSocketFd, user_data: u64) -> bool needs { std.sys.Net }
fn std.sys.Uring.push_poll_wake(mut u: std.sys.Uring, w: std.sys.UringWake, user_data: u64) -> bool
fn std.sys.Uring.push_recv_mshot(mut u: std.sys.Uring, fd: std.sys.NativeSocketFd, user_data: u64) -> bool needs { std.sys.Net }
fn std.sys.Uring.push_send(mut u: std.sys.Uring, fd: std.sys.NativeSocketFd, move tx: std.bytes.Bytes, from: u64, user_data: u64) -> std.sys.UringSendPush needs { std.sys.Net }
fn std.sys.Uring.push_cancel_raw(mut u: std.sys.Uring, target_user_data: u64, user_data: u64) -> bool
fn std.sys.Uring.push_cancel_recv(mut u: std.sys.Uring, target_user_data: u64, user_data: u64) -> bool
fn std.sys.Uring.push_cancel_accept(mut u: std.sys.Uring, target_user_data: u64, user_data: u64) -> bool
fn std.sys.Uring.push_cancel_send(mut u: std.sys.Uring, target_user_data: u64, user_data: u64) -> bool
fn std.sys.Uring.push_cancel_any(mut u: std.sys.Uring, user_data: u64) -> bool
fn std.sys.Uring.push_timeout(mut u: std.sys.Uring, delay_ns: u64, user_data: u64) -> bool
fn std.sys.Uring.sq_pending_count(u: std.sys.Uring) -> u32
fn std.sys.Uring.send_inflight(u: std.sys.Uring) -> u32
fn std.sys.Uring.take_send_buf(mut u: std.sys.Uring) -> std.bytes.Bytes
fn std.sys.Uring.submit_and_wait(mut u: std.sys.Uring, min_complete: u32) -> i32
fn std.sys.Uring.pop_cqe(mut u: std.sys.Uring) -> std.sys.UringCqe
fn std.sys.Uring.commit_cq(u: std.sys.Uring)
fn std.sys.Uring.copy_buf_into(u: std.sys.Uring, bid: u16, len: u32, mut dst: std.bytes.Bytes)
fn std.sys.Uring.recycle_buf(mut u: std.sys.Uring, bid: u16)
fn std.sys.win_error_to_io(code: u32, path: str) -> std.sys.IoError
fn std.sys.win_exit_code_to_exit(code: u32) -> std.sys.Exit
fn std.sys.win_is_batch_extension(path: str) -> bool
fn std.sys.win_is_native_binary_extension(path: str) -> bool
fn std.sys.win_parse_path_dirs(path_env: str) -> Vec<str>
fn std.sys.win_parse_pathext_for(pathext_env: str, mode: std.sys.WhichMode) -> Vec<str>
fn std.sys.win_parse_pathext(pathext_env: str) -> Vec<str>
fn std.sys.win_quote_arg(arg: str) -> str
fn std.sys.win_build_command_line(program: str, args: Vec<str>) -> str
fn std.sys.win_command_line_for(cmd: std.sys.Command) -> str
fn std.sys.win_sort_env(entries: Vec<str>) -> Vec<str>
fn std.sys.win_build_env_block(entries: Vec<str>) -> Vec<u16>
struct std.tape.Span { len_slot: u64, start: u64, end: u64 }
enum std.tape.TapeMode { Explore, ShrinkCandidate, StrictReplay }
struct std.tape.Drift { at: u64, width: u64 }
struct std.tape.Note { name: str, value: str }
struct std.Tape { draws: Vec<u64>, spans: Vec<std.tape.Span>, at: u64, depth: u64, rejected: bool, rng: std.rand.Rng, mode: std.tape.TapeMode, bad: Option<std.tape.Drift>, max_draws: u64 = 0u64, draw_limit_triggered: bool = false, tracing: bool = false, notes: Vec<std.tape.Note> = [], zeros_only: bool = false, bias_edges: bool = false }
fn std.Tape.set_draw_limit(mut t: std.Tape, limit: u64)
fn std.Tape.draw_limit_hit(mut t: std.Tape) -> bool
fn std.tape.fresh(seed: u64) -> std.Tape
fn std.tape.fresh_biased(seed: u64) -> std.Tape
fn std.tape.zeros() -> std.Tape
fn std.Tape.replaying(draws: Vec<u64>) -> std.Tape
fn std.Tape.replaying_strict(draws: Vec<u64>) -> std.Tape
fn std.tape.check_exact(t: std.Tape) -> Option<str>
fn std.Tape.pick(mut t: std.Tape, n: u64) -> u64 requires n >= 1
fn std.Tape.drift(mut t: std.Tape, width: u64)
fn std.Tape.pick_any(mut t: std.Tape) -> u64
fn std.Tape.uint_span(mut t: std.Tape, lo: u64, hi: u64) -> u64 requires lo <= hi
fn std.Tape.int_span(mut t: std.Tape, lo: i64, hi: i64) -> i64 requires lo <= hi
fn std.Tape.enter(mut t: std.Tape) -> bool
fn std.Tape.step_in(mut t: std.Tape)
fn std.Tape.leave(mut t: std.Tape)
fn std.Tape.reject(mut t: std.Tape)
fn std.Tape.assume(mut t: std.Tape, cond: bool)
fn std.Tape.bool(mut t: std.Tape) -> bool
fn std.Tape.set_tracing(mut t: std.Tape, enabled: bool)
fn std.Tape.trace(t: std.Tape) -> [std.tape.Note]
fn std.Tape.show<T: std.Show>(mut t: std.Tape, name: str, value: T)
fn std.Tape.mark(mut t: std.Tape, len_slot: u64, start: u64)
fn std.Tape.used_draws(t: std.Tape) -> Vec<u64>
fn std.tape.replace_slot(draws: Vec<u64>, at: u64, v: u64) -> Vec<u64>
fn std.tape.delete_span(draws: Vec<u64>, s: std.tape.Span) -> Vec<u64>
fn std.tape.shortlex_lt(cand: Vec<u64>, best: Vec<u64>) -> bool
struct std.tape.Replay { suite: str, seed: u64, draws: Vec<u64> }
fn std.tape.replay_token(name: str, seed: u64, draws: Vec<u64>) -> str
fn std.parse_token_u64(token: str, start: u64, end: u64) -> u64 fails { std.Malformed, std.Overflow }
fn std.tape.decode_token(token: str) -> std.tape.Replay fails { std.Malformed, std.Overflow }
struct std.tape.ShrinkCursor.Stats { steps: u64, accepted: u64, exhausted: bool }
enum std.tape.ShrinkCursor.Stage { Seed, Reduce, Reframe, Done }
struct std.tape.ShrinkCursor { .. }
fn std.tape.ShrinkCursor.new(move failing_tape: std.Tape, max_steps: u64) -> ShrinkCursor
fn std.tape.ShrinkCursor.for_frames(move failing_tape: std.Tape, max_steps: u64, max_frame_steps: u64) -> ShrinkCursor
fn std.tape.ShrinkCursor.set_max_planned(mut c: ShrinkCursor, limit: Option<u64>)
fn std.tape.ShrinkCursor.stage(c: ShrinkCursor) -> ShrinkCursor.Stage
fn std.tape.ShrinkCursor.best(c: ShrinkCursor) -> view std.Tape
fn std.tape.ShrinkCursor.stats(c: ShrinkCursor) -> ShrinkCursor.Stats
fn std.tape.ShrinkCursor.next_candidate(mut c: ShrinkCursor) -> Option<std.Tape>
fn std.tape.ShrinkCursor.record_tape(mut c: ShrinkCursor, move t: std.Tape) -> bool
fn std.tape.ShrinkCursor.record_reject(mut c: ShrinkCursor)
fn std.tape.ShrinkCursor.cancel_pending(mut c: ShrinkCursor)
fn std.tape.ShrinkCursor.trim_tail(mut c: ShrinkCursor)
fn std.tape.ShrinkCursor.repair_drift(mut c: ShrinkCursor, drift: std.tape.Drift, mut candidate: Vec<u64>, observed: [u64],) -> bool
struct std.tasks.NoError { .. }
struct std.tasks.Cancelled {}
struct std.tasks.Timeout {}
struct std.tasks.CancelToken { .. }
fn std.tasks.CancelToken.cancel(tok: CancelToken) needs { Tasks }
fn std.tasks.CancelToken.is_cancelled(tok: CancelToken) -> bool needs { Tasks }
fn std.tasks.job_id() -> u64
struct std.tasks.CancelWaitNode { .. }
struct std.tasks.ScopeFrame { max_concurrency: std.Option<u64>, priv _: std.Pinned, .. }
fn std.tasks.ScopeFrame.token(f: ScopeFrame) -> CancelToken
struct std.tasks.TaskCell { .. }
const std.tasks.TASK_BOX_DONE: u64 = 1u64
const std.tasks.TASK_BOX_CANCELLED: u64 = 2u64
const std.tasks.TASK_BOX_INTERRUPTED: u64 = 8u64
const std.tasks.TASK_BOX_PAYLOAD: u64 = 16u64
linear struct std.tasks.Task<T, E> { .. }
fn std.tasks.Task.id<T: ?Discard, E>(t: Task<T, E>) -> u64
fn std.tasks.Task.join<T: ?Discard, E>(move t: Task<T, E>) -> std.Result<T, E> needs { Tasks }
fn std.tasks.Task.join_ok<T: ?Discard>(move t: Task<T, NoError>) -> T needs { Tasks }
fn std.tasks.Task.cancel<T, E>(move t: Task<T, E>) needs { Tasks }
service std.tasks.Tasks
fn std.tasks.Tasks.scope_enter(parent: CancelToken, max_concurrency: std.Option<u64>) -> ScopeFrame from {}
fn std.tasks.Tasks.scope_exit(frame: ScopeFrame)
fn std.tasks.Tasks.token(frame: ScopeFrame) -> CancelToken from { frame }
fn std.tasks.Tasks.scope_context(next: Option<CancelToken>) -> CancelToken from {}
fn std.tasks.Tasks.fork(frame: ScopeFrame, job: () -> ()) -> Task<(), NoError> from {}
fn std.tasks.Tasks.join(task_id: u64, cell: TaskCell)
fn std.tasks.Tasks.join_raw(move task: Task<(), NoError>)
fn std.tasks.Tasks.cancel(token: CancelToken)
fn std.tasks.Tasks.is_cancelled(token: CancelToken) -> bool
fn std.tasks.Tasks.yield_now(frame: ScopeFrame) -> u64
fn std.tasks.Tasks.width() -> u64
fn std.tasks.Tasks.carrier_limit() -> u64
fn std.tasks.scope_token() -> CancelToken needs { Tasks }
fn std.tasks.scope_cancelled() -> bool
fn std.tasks.scope_watches(tok: CancelToken) -> bool
fn std.tasks.CancelToken.wait(tok: CancelToken) needs { Tasks }
fn std.tasks.CancelToken.wait_timeout(tok: CancelToken, timeout_ns: u64) -> bool needs { Tasks }
fn std.tasks.sleep(d: std.time.Duration) needs { Tasks } fails { Cancelled }
struct std.tasks.CancelSource { .. }
fn std.tasks.CancelSource.new() -> CancelSource
fn std.tasks.CancelSource.share(s: CancelSource) -> CancelSource
fn std.tasks.CancelSource.token(s: CancelSource) -> CancelToken from { s }
fn std.tasks.CancelSource.cancel(s: CancelSource)
fn std.tasks.CancelSource.is_cancelled(s: CancelSource) -> bool
fn std.tasks.CancelSource.close(move s: CancelSource)
fn std.tasks.fiber_spawn(job: () -> ()) -> u64
fn std.tasks.fiber_join(id: u64)
fn std.tasks.fiber_yield()
fn std.tasks.fiber_sleep(ns: u64)
fn std.tasks.fiber_now() -> u64
fn std.tasks.fiber_seed(seed: u64)
layer std.tasks.SimClock: std.sys.Clock
layer std.tasks.Tasks.Deterministic: Tasks
layer std.tasks.PoolTasks: Tasks
fn std.tasks.par_map<T: ?Discard, U>(items: [T], f: T -> U from {}) -> Vec<U> needs { Tasks }
fn std.tasks.par_for<T>(items: [T], f: T -> () from {}) needs { Tasks }
fn std.tasks.parallel_for(workers: u64, f: u64 -> () from {}) needs { Tasks }
fn std.tasks.run_workers<T>(workers: u64, run_one: u64 -> T from {}) -> Vec<T> needs { Tasks }
fn std.tasks.par_for_chunks_mut<T: std.Portable>(mut items: [T], chunk_len: u64, f: (u64, mut [T]) -> () from {}) needs { Tasks }
fn std.tasks.par_map_dynamic<T: std.Shareable, U: std.Portable>(items: [T], chunk_len: u64, f: T -> U from {}) -> Vec<U> needs { Tasks }
fn std.tasks.for_n_bounded<T: std.Portable>(n: u64, max_concurrency: u64, f: u64 -> T from {}) -> Vec<T> needs { Tasks } requires max_concurrency > 0u64
fn std.tasks.for_n_unordered(n: u64, max_concurrency: u64, f: u64 -> () from {}) needs { Tasks } requires max_concurrency > 0u64
fn std.tasks.all_n<T: std.Portable, E: std.Portable>(n: u64, max_concurrency: u64, f: u64 -> std.Result<T, E> from {}) -> std.Result<Vec<T>, E> needs { Tasks } requires max_concurrency > 0u64
fn std.tasks.race_n_ok<T: std.Portable, E: std.Portable>(n: u64, max_concurrency: u64, f: u64 -> std.Result<T, E> from {}) -> std.Result<T, E> needs { Tasks } requires n > 0u64 && max_concurrency > 0u64
layer std.sys.Fs.Empty: std.sys.Fs
fn std.test.verify_copy_contract(root: str) needs { std.sys.Fs, std.test.Asserts } fails { std.sys.IoError, std.Malformed }
fn std.test.verify_write_atomic_contract(root: str) needs { std.sys.Fs, std.test.Asserts } fails { std.sys.IoError, std.Malformed }
fn std.test.verify_write_at_contract(root: str) needs { std.sys.Fs, std.test.Asserts } fails { std.sys.IoError }
fn std.test.verify_range_lock_contract(root: str) needs { std.sys.Fs, std.test.Asserts } fails { std.sys.IoError }
fn std.test.find_clang_in(flavor: std.path.PathFlavor) -> str needs { std.sys.Env, std.sys.Fs }
fn std.test.find_clang() -> str needs { std.sys.Env, std.sys.Fs }
struct std.test.ClangFile { name: str, text: str }
fn std.test.assert_clang_c11(prefix: str, files: [ClangFile], checks: [str], extra_flags: [str],) needs { std.sys.Fs, std.sys.Env, std.sys.Process } fails { std.sys.IoError, std.sys.Nonzero }
fn std.test.make_dir_link_in(flavor: std.path.PathFlavor, link_path: str, target: str) needs { std.sys.Env, std.sys.Process } fails { std.sys.IoError }
fn std.test.make_dir_link(link_path: str, target: str) needs { std.sys.Env, std.sys.Process } fails { std.sys.IoError }
fn std.test.try_make_file_link_in(flavor: std.path.PathFlavor, link_path: str, target: str) -> bool needs { std.sys.Env, std.sys.Process } fails { std.sys.IoError }
fn std.test.try_make_file_link(link_path: str, target: str) -> bool needs { std.sys.Env, std.sys.Process } fails { std.sys.IoError }
layer std.sys.Stdio.Null: std.sys.Stdio
layer std.sys.Stdio.BrokenPipe: std.sys.Stdio
layer std.sys.Stdio.Full: std.sys.Stdio
shareable service std.sys.Stdio.CaptureControl
fn std.sys.Stdio.CaptureControl.feed(bytes: [u8])
fn std.sys.Stdio.CaptureControl.feed_text(s: str)
fn std.sys.Stdio.CaptureControl.set_tty(on: bool)
fn std.sys.Stdio.CaptureControl.stdout_bytes() -> Vec<u8>
fn std.sys.Stdio.CaptureControl.stderr_bytes() -> Vec<u8>
fn std.sys.Stdio.CaptureControl.stdout_text() -> str fails { std.Malformed }
fn std.sys.Stdio.CaptureControl.stderr_text() -> str fails { std.Malformed }
fn std.sys.Stdio.CaptureControl.stdin_left() -> u64
fn std.sys.Stdio.CaptureControl.clear_stdout()
fn std.sys.Stdio.CaptureControl.clear_stderr()
layer std.sys.Stdio.Capture: std.sys.Stdio, std.sys.Stdio.CaptureControl
fn std.sys.Stdio.Capture.feed(bytes: [u8]) needs { std.sys.Stdio.CaptureControl }
fn std.sys.Stdio.Capture.feed_text(s: str) needs { std.sys.Stdio.CaptureControl }
fn std.sys.Stdio.Capture.set_tty(on: bool) needs { std.sys.Stdio.CaptureControl }
fn std.sys.Stdio.Capture.stdout_bytes() -> Vec<u8> needs { std.sys.Stdio.CaptureControl }
fn std.sys.Stdio.Capture.stderr_bytes() -> Vec<u8> needs { std.sys.Stdio.CaptureControl }
fn std.sys.Stdio.Capture.stdout_text() -> str needs { std.sys.Stdio.CaptureControl } fails { std.Malformed }
fn std.sys.Stdio.Capture.stderr_text() -> str needs { std.sys.Stdio.CaptureControl } fails { std.Malformed }
fn std.sys.Stdio.Capture.stdin_left() -> u64 needs { std.sys.Stdio.CaptureControl }
fn std.sys.Stdio.Capture.clear_stdout() needs { std.sys.Stdio.CaptureControl }
fn std.sys.Stdio.Capture.clear_stderr() needs { std.sys.Stdio.CaptureControl }
shareable service std.sys.Env.TestControl
fn std.sys.Env.TestControl.set(name: str, value: str)
fn std.sys.Env.TestControl.set_bytes(name: str, value: [u8]) fails { std.Malformed }
fn std.sys.Env.TestControl.unset(name: str)
fn std.sys.Env.TestControl.push_arg(a: str)
fn std.sys.Env.TestControl.push_arg_bytes(a: [u8])
fn std.sys.Env.TestControl.clear_args()
fn std.sys.Env.TestControl.set_hostname(h: str)
fn std.sys.Env.TestControl.var_count() -> u64
layer std.sys.Env.Test: std.sys.Env, std.sys.Env.TestControl
fn std.sys.Env.Test.set(name: str, value: str) needs { std.sys.Env.TestControl }
fn std.sys.Env.Test.set_bytes(name: str, value: [u8],) needs { std.sys.Env.TestControl } fails { std.Malformed }
fn std.sys.Env.Test.unset(name: str) needs { std.sys.Env.TestControl }
fn std.sys.Env.Test.push_arg(a: str) needs { std.sys.Env.TestControl }
fn std.sys.Env.Test.push_arg_bytes(a: [u8]) needs { std.sys.Env.TestControl }
fn std.sys.Env.Test.clear_args() needs { std.sys.Env.TestControl }
fn std.sys.Env.Test.set_hostname(h: str) needs { std.sys.Env.TestControl }
fn std.sys.Env.Test.var_count() -> u64 needs { std.sys.Env.TestControl }
layer std.sys.Clock.Fixed: std.sys.Clock
shareable service std.sys.Clock.TestControl
fn std.sys.Clock.TestControl.advance(d: std.time.Duration)
fn std.sys.Clock.TestControl.set_step(d: std.time.Duration)
fn std.sys.Clock.TestControl.reset()
fn std.sys.Clock.TestControl.reading() -> u64
layer std.sys.Clock.Test: std.sys.Clock, std.sys.Clock.TestControl
fn std.sys.Clock.Test.advance(d: std.time.Duration) needs { std.sys.Clock.TestControl }
fn std.sys.Clock.Test.set_step(d: std.time.Duration) needs { std.sys.Clock.TestControl }
fn std.sys.Clock.Test.reset() needs { std.sys.Clock.TestControl }
fn std.sys.Clock.Test.reading() -> u64 needs { std.sys.Clock.TestControl }
layer std.sys.TlsRoots.Empty: std.sys.TlsRoots
shareable service std.sys.TlsRoots.TestControl
fn std.sys.TlsRoots.TestControl.set_pem(bytes: [u8])
fn std.sys.TlsRoots.TestControl.set_der(certs: Vec<Vec<u8>>)
fn std.sys.TlsRoots.TestControl.set_error(kind: std.sys.IoKind, path: str)
layer std.sys.TlsRoots.Test: std.sys.TlsRoots, std.sys.TlsRoots.TestControl
fn std.sys.TlsRoots.Test.set_pem(bytes: [u8]) needs { std.sys.TlsRoots.TestControl }
fn std.sys.TlsRoots.Test.set_der(certs: Vec<Vec<u8>>) needs { std.sys.TlsRoots.TestControl }
fn std.sys.TlsRoots.Test.set_error(kind: std.sys.IoKind, path: str) needs { std.sys.TlsRoots.TestControl }
struct std.test.MemFs { tree: std.sim.MemTree }
fn std.test.MemFs.new() -> MemFs
fn std.test.MemFs.symlink(mut fs: MemFs, link_path: str, target: str) fails { std.sys.IoError }
fn std.test.MemFs.read(fs: MemFs, path: str) -> Vec<u8> fails { std.sys.IoError }
fn std.test.MemFs.read_into(fs: MemFs, path: str, mut into: std.bytes.Bytes) fails { std.sys.IoError }
fn std.test.MemFs.read_text(fs: MemFs, path: str) -> str fails { std.sys.IoError, std.Malformed }
fn std.test.MemFs.write(mut fs: MemFs, path: str, bytes: Vec<u8>) fails { std.sys.IoError }
fn std.test.MemFs.list(fs: MemFs, dir: str) -> Vec<std.sys.DirEntry> fails { std.sys.IoError }
fn std.test.MemFs.stat(fs: MemFs, path: str) -> std.sys.Stat fails { std.sys.IoError }
fn std.test.MemFs.remove(mut fs: MemFs, path: str) fails { std.sys.IoError }
fn std.test.MemFs.rename(mut fs: MemFs, from: str, to: str) fails { std.sys.IoError }
fn std.test.MemFs.exchange(mut fs: MemFs, from: str, to: str) fails { std.sys.IoError }
fn std.test.MemFs.create_dir(mut fs: MemFs, path: str) fails { std.sys.IoError }
fn std.test.MemFs.exists(fs: MemFs, path: str) -> bool fails { std.sys.IoError }
fn std.test.MemFs.make_dir_all(mut fs: MemFs, path: str) fails { std.sys.IoError }
fn std.test.MemFs.remove_tree(mut fs: MemFs, path: str) fails { std.sys.IoError }
fn std.test.MemFs.read_link(fs: MemFs, path: str) -> str fails { std.sys.IoError }
fn std.test.MemFs.resolve(fs: MemFs, path: str) -> str fails { std.sys.IoError }
linear struct std.sys.MemoryVolume { .. }
fn std.sys.MemoryVolume.new() -> std.sys.MemoryVolume
fn std.sys.MemoryVolume.close(move v: std.sys.MemoryVolume)
service std.sys.VolumeSwap
fn std.sys.VolumeSwap.swap(mut v: std.sys.MemoryVolume)
layer std.sys.MemFs(): std.sys.Fs, std.sys.VolumeSwap
linear struct std.test.TempDir { .. }
fn std.test.tmp_base_in(flavor: std.path.PathFlavor) -> str needs { std.sys.Env }
fn std.test.tmp_root() -> str needs { std.sys.Env, std.sys.Fs } fails { std.sys.IoError }
fn std.test.TempDir.new() -> std.test.TempDir needs { std.sys.Env, std.sys.Fs } fails { std.sys.IoError }
fn std.test.TempDir.with_prefix(prefix: str) -> std.test.TempDir needs { std.sys.Env, std.sys.Fs } fails { std.sys.IoError }
fn std.test.TempDir.new_in(base: str, prefix: str) -> std.test.TempDir needs { std.sys.Fs } fails { std.sys.IoError }
fn std.test.TempDir.path(t: std.test.TempDir) -> str
fn std.test.TempDir.join(t: std.test.TempDir, rel: str) -> str fails { std.sys.IoError }
fn std.test.TempDir.close(move t: std.test.TempDir) needs { std.sys.Fs } fails { std.sys.IoError }
fn std.test.TempDir.close_quiet(move t: std.test.TempDir) needs { std.sys.Fs }
fn std.test.TempDir.keep(move t: std.test.TempDir) -> str
fn std.test.with_temp_dir<T>(prefix: str, body: str -> T from { body } fails E) -> T needs { std.sys.Env, std.sys.Fs } fails { std.sys.IoError, E }
fn std.test.with_temp_dir_in<T>(base: str, prefix: str, body: str -> T from { body } fails E) -> T needs { std.sys.Fs } fails { std.sys.IoError, E }
enum std.test.TrapKind { IntegerOverflow, DivisionByZero, ShiftOutOfBounds, BoundsCheck, RequiresViolation, EnsuresViolation, ArenaOutOfMemory, StepBudgetExceeded, AssertionFailed, Utf8Boundary, HeapBudgetExceeded, CallbackOffThread, HostMemoryLimit, HostDepthLimit, BufferCopyBudgetExceeded, HostStepLimit, EmptyRead, UseAfterFree, DoubleFree, ChangeUnderView, Deadlock }
fn std.test.TrapKind.code(k: TrapKind) -> u8
fn std.test.TrapKind.label(k: TrapKind) -> str
extern service std.test.TrapChild
fn std.test.TrapChild.fork() -> i32 fails { std.os.Errno } = "fork"
fn std.test.TrapChild.wait(pid: i32, mut status: std.sys.SpawnStatus, options: i32) -> i32 fails { std.os.Errno } = "waitpid"
fn std.test.TrapChild.pipe(mut fds: std.sys.PipePair) -> i32 fails { std.os.Errno } = "pipe"
fn std.test.TrapChild.dup2(oldfd: i32, newfd: i32) -> i32 fails { std.os.Errno } = "dup2"
fn std.test.TrapChild.alarm(seconds: u32) -> u32 = "alarm"
fn std.test.wait_status(pid: i32) -> i32 needs { std.test.TrapChild } fails { std.os.Errno }
fn std.test.child_report(run: () -> ()) -> (i32, str) needs { std.os.Libc, std.test.TrapChild } fails { std.os.Errno }
fn std.test.expect_trap(run: () -> ()) needs { std.test.TrapChild, std.test.Asserts }
fn std.test.expect_trap_msg(needle: str, run: () -> ()) needs { std.test.TrapChild, std.test.Asserts }
fn std.test.expect_trap_kind(kind: TrapKind, run: () -> ()) needs { std.test.TrapChild, std.test.Asserts }
fn std.test.expect_exit(want: i32, run: () -> ()) needs { std.test.TrapChild, std.test.Asserts }
fn std.test.expect_clean(run: () -> ()) needs { std.test.TrapChild, std.test.Asserts }
fn std.test.run_child(run: () -> ()) -> i32 needs { std.test.TrapChild } fails { std.os.Errno }
fn std.text.byte(s: str, i: u64) -> u8 = @intrinsic("str_byte")
fn std.text.len(s: str) -> u64 = @intrinsic("str_len")
fn std.text.concat(a: str, b: str) -> str = @intrinsic("str_concat")
fn std.text.with_capacity(cap: u64) -> str
fn std.text.reserve(mut s: str, spare: u64)
fn std.text.clear(mut s: str)
fn std.text.zeroize(mut s: str)
fn std.text.from_scalar(c: u32) -> str = @intrinsic("str_from_char")
type std.text.Ascii = u8 where self < 128
type std.text.Char = u32 where self < 1114112 && (self < 55296 || self > 57343)
fn std.text.push(mut s: str, x: str) = @intrinsic("str_push")
fn std.text.push_byte(mut s: str, b: u8) requires b < 128
fn std.text.push_char(mut s: str, c: std.text.Char)
fn std.text.push_scalar(mut s: str, c: u32)
fn std.text.push_ascii(mut s: str, c: std.text.Ascii)
fn std.text.push_bool(mut s: str, x: bool)
fn std.text.push_utf8(mut s: str, bytes: [u8]) fails { std.Malformed }
fn std.text.matches_at(s: str, at: u64, needle: str) -> bool
fn std.text.find_from(s: str, needle: str, from: u64) -> u64 fails { NotFound }
fn std.text.find(s: str, needle: str) -> u64 fails { NotFound }
fn std.text.rfind(s: str, needle: str) -> u64 fails { NotFound }
fn std.text.contains(s: str, needle: str) -> bool
fn std.text.starts_with(s: str, prefix: str) -> bool
fn std.text.ends_with(s: str, suffix: str) -> bool
fn std.text.strip_prefix(s: str, prefix: str) -> str fails { NotFound }
fn std.text.strip_suffix(s: str, suffix: str) -> str fails { NotFound }
fn std.text.count(s: str, needle: str) -> u64
fn std.text.cmp(a: str, b: str) -> Ordering
fn std.text.trim_start(s: str) -> str
fn std.text.trim_start_view(s: str) -> view str
fn std.text.trim_end(s: str) -> str
fn std.text.trim_end_view(s: str) -> view str
fn std.text.trim_view(s: str) -> view str
fn std.text.trim(s: str) -> str
fn std.text.skip_bytes(s: str, from: u64, pred: u8 -> bool) -> u64
fn std.text.rskip_bytes(s: str, to: u64, pred: u8 -> bool) -> u64
fn std.text.find_byte_from(s: str, from: u64, pred: u8 -> bool) -> Option<u64>
fn std.text.trim_bytes(s: str, pred: u8 -> bool) -> str
fn std.text.replace(s: str, from: str, to: str) -> str
fn std.text.replace_ascii_byte(s: str, from: u8, to: u8) -> str requires from < 128 && to < 128
fn std.text.repeat(s: str, n: u64) -> str
fn std.text.from_utf8_slice(bytes: [u8]) -> str fails { std.Malformed }
fn std.text.from_utf8_lossy(bytes: [u8]) -> str
fn std.text.windows_1252_char(b: u8) -> std.text.Char
fn std.text.from_windows_1252(bytes: [u8]) -> str
fn std.text.push_windows_1252(mut s: str, bytes: [u8])
fn std.text.parse_u64(s: str) -> u64 fails { std.Malformed, std.Overflow }
fn std.text.parse_i64(s: str) -> i64 fails { std.Malformed, std.Overflow }
fn std.text.damerau_levenshtein(a: str, b: str, cap: u64) -> Option<u64>
struct std.text.Builder { .. }
fn std.text.Builder.new() -> std.text.Builder
fn std.text.Builder.with_capacity(cap: u64) -> std.text.Builder
fn std.text.Builder.from_str(s: str) -> std.text.Builder
fn std.text.Builder.from_bytes(move bytes: std.bytes.Bytes) -> std.text.Builder fails { std.Malformed }
impl std.Default for std.text.Builder
impl std.Eq for std.text.Builder
impl std.Show for std.text.Builder
fn std.text.Builder.len(b: std.text.Builder) -> u64
fn std.text.Builder.is_empty(b: std.text.Builder) -> bool
fn std.text.Builder.capacity(b: std.text.Builder) -> u64
fn std.text.Builder.byte(b: std.text.Builder, i: u64) -> u8
fn std.text.Builder.is_char_boundary(b: std.text.Builder, at: u64) -> bool
fn std.text.Builder.floor_char_boundary(b: std.text.Builder, at: u64) -> u64
fn std.text.Builder.reserve(mut b: std.text.Builder, spare: u64)
fn std.text.Builder.clear(mut b: std.text.Builder)
fn std.text.Builder.truncate(mut b: std.text.Builder, len: u64) requires len >= b.len() || b.is_char_boundary(len)
fn std.text.Builder.zeroize(mut b: std.text.Builder)
fn std.text.Builder.view_of(b: std.text.Builder) -> [u8]
fn std.text.Builder.to_str(b: std.text.Builder) -> str
fn std.text.Builder.finish(move b: std.text.Builder) -> str
fn std.text.Builder.into_bytes(move b: std.text.Builder) -> std.bytes.Bytes
fn std.text.Builder.push_str(mut b: std.text.Builder, s: str)
fn std.text.Builder.push_str_range(mut b: std.text.Builder, s: str, from: u64, count: u64) requires from <= s.len() && count <= s.len() - from && s.is_char_boundary(from) && s.is_char_boundary(from + count)
fn std.text.Builder.push_line(mut b: std.text.Builder, s: str)
fn std.text.Builder.push_byte(mut b: std.text.Builder, byte: u8) requires byte < 128
fn std.text.Builder.push_ascii(mut b: std.text.Builder, c: std.text.Ascii)
fn std.text.Builder.push_char(mut b: std.text.Builder, c: std.text.Char)
fn std.text.Builder.push_scalar(mut b: std.text.Builder, cp: u32) -> u64
fn std.text.Builder.push_utf8(mut b: std.text.Builder, bytes: [u8]) fails { std.Malformed }
fn std.text.Builder.push_utf8_lossy(mut b: std.text.Builder, bytes: [u8])
fn std.text.Builder.push_bool(mut b: std.text.Builder, v: bool)
fn std.text.Builder.push_u64(mut b: std.text.Builder, x: u64)
fn std.text.Builder.push_i64(mut b: std.text.Builder, x: i64)
fn std.text.Builder.push_hex(mut b: std.text.Builder, x: u64, width: u64, case: std.enc.Case)
fn std.text.Builder.push_show<T: std.Show + ?Discard>(mut b: std.text.Builder, x: T)
fn std.text.into_bytes(move s: str) -> std.bytes.Bytes
fn std.text.from_utf8(bs: Vec<u8>) -> str fails { std.Malformed }
fn std.text.to_hex(bs: Vec<u8>) -> str
fn std.text.from_hex(s: str) -> Vec<u8> fails { std.Malformed }
fn std.text.is_ascii_space(b: u8) -> bool
fn std.text.is_ascii_digit(b: u8) -> bool
fn std.text.is_ascii_upper(b: u8) -> bool
fn std.text.is_ascii_lower(b: u8) -> bool
fn std.text.is_ascii_alpha(b: u8) -> bool
fn std.text.is_ascii_alnum(b: u8) -> bool
fn std.text.is_ascii_hexdigit(b: u8) -> bool
fn std.text.ascii_lower(b: u8) -> u8
fn std.text.ascii_upper(b: u8) -> u8
fn std.text.camel_case(name: str, sep: u8) -> str
fn std.text.eq_ignore_ascii_case(a: str, b: str) -> bool
fn std.text.ascii_lower_str(s: str) -> str
fn std.text.ascii_upper_str(s: str) -> str
fn std.text.lower(s: str) -> str
fn std.text.upper(s: str) -> str
fn std.text.find_fold_from(s: str, needle: str, from: u64) -> u64 fails { NotFound }
fn std.text.push_f64(mut s: str, x: f64, decimals: u8) requires decimals <= 18
fn std.text.push_f64_trimmed(mut s: str, x: f64, decimals: u8) requires decimals <= 18
fn std.text.push_f64_ties_even(mut s: str, x: f64, decimals: u8) requires decimals <= 18
fn std.text.push_f32(mut s: str, x: f32, decimals: u8) requires decimals <= 18
fn std.text.push_f32_ties_even(mut s: str, x: f32, decimals: u8) requires decimals <= 18
fn std.text.push_f64_sci(mut s: str, x: f64, decimals: u8) requires decimals <= 18
fn std.text.push_f32_sci(mut s: str, x: f32, decimals: u8) requires decimals <= 18
fn std.text.fmt_f64_fixed(x: f64, decimals: u64) -> str
fn std.text.fmt_f32_fixed(x: f32, decimals: u64) -> str
fn std.text.fmt_f64_fixed_ties_even(x: f64, decimals: u64) -> str
fn std.text.fmt_f32_fixed_ties_even(x: f32, decimals: u64) -> str
fn std.text.fmt_f64_sci(x: f64, decimals: u64) -> str
fn std.text.fmt_f32_sci(x: f32, decimals: u64) -> str
fn std.text.push_f64_shortest(mut s: str, x: f64)
fn std.text.push_f64_shortest_compact(mut s: str, x: f64)
fn std.text.push_f32_shortest(mut s: str, x: f32)
fn std.text.decimal_len(x: u64) -> u64
fn std.text.push_u64(mut s: str, x: u64)
fn std.text.push_u64_pad_start(mut s: str, x: u64, width: u64, fill: std.text.Char)
fn std.text.write_decimal(mut out: [u8], at: u64, x: u64) -> u64
fn std.text.write_i64(mut out: [u8], at: u64, x: i64) -> u64
fn std.text.i64_len(x: i64) -> u64
fn std.text.push_i64(mut s: str, x: i64)
fn std.text.push_pad_start(mut s: str, x: str, width: u64, fill: std.text.Char)
fn std.text.push_pad_end(mut s: str, x: str, width: u64, fill: std.text.Char)
fn std.text.push_quoted(mut s: str, x: str)
fn std.text.fmt_quoted(x: str) -> str
fn std.text.show<T: std.Show + ?Discard>(x: T) -> str
fn std.text.find_byte_in(s: str, from: u64, to: u64, c: u8) -> u64 requires from <= to && to <= s.len ensures { r => r >= from && r <= to }
fn std.text.find_sub_in(s: str, from: u64, to: u64, needle: str) -> Option<u64> requires from <= to && to <= s.len
fn std.text.lines(s: str) -> Vec<str>
fn std.text.is_empty(s: str) -> bool
fn std.text.trim_matches(s: str, cut: str) -> str
fn std.text.splitn(s: str, sep: str, n: u64) -> Vec<str>
fn std.text.push_hex_u64(mut s: str, x: u64, width: u64)
fn std.text.push_hex_u64_upper(mut s: str, x: u64, width: u64)
fn std.text.fmt_hex_u64(x: u64, width: u64) -> str
fn std.text.fmt_hex_u64_upper(x: u64, width: u64) -> str
fn std.text.push_row(mut s: str, cells: Vec<str>, widths: Vec<u64>)
fn std.text.column_widths(rows: Vec<Vec<str>>) -> Vec<u64>
fn std.text.next_field(s: str, sep: str, mut at: u64) -> str fails { NotFound } requires sep.len > 0
struct std.text.Pair { before: str, after: str }
fn std.text.split_once(s: str, sep: str) -> std.text.Pair fails { NotFound }
fn std.text.rsplit_once(s: str, sep: str) -> std.text.Pair fails { NotFound }
fn std.text.split(s: str, sep: str) -> Vec<str>
fn std.text.split_views(s: str, move sep: str) -> Vec<view str>
fn std.text.lines_views(s: str) -> Vec<view str>
fn std.text.next_word(s: str, at: u64) -> (u64, u64)
fn std.text.words_views(s: view str) -> Vec<view str>
fn std.text.split_whitespace(s: str) -> Vec<str>
fn std.text.join(parts: Vec<str>, sep: str) -> str
fn std.text.scalar_len(lead: u8) -> u64
fn std.text.is_ascii(s: str) -> bool
fn std.text.is_char_boundary(s: str, at: u64) -> bool
fn std.text.get_view(s: str, from: u64, to: u64) -> Option<view str>
fn std.text.floor_char_boundary(s: str, at: u64) -> u64
fn std.text.char_count(s: str) -> u64
struct std.text.Decoded { c: std.text.Char, len: u64 }
fn std.text.scalar_char(want: u64, len: u64, c: u32, whole: bool) -> std.text.Char
fn std.text.decode_char(s: str, at: u64) -> std.text.Decoded requires at < s.len && s.is_char_boundary(at)
fn std.text.decode_char_bounded(s: str, at: u64, limit: u64) -> std.text.Decoded
struct std.text.Chars { s: view str, at: u64 }
fn std.text.chars(s: view str) -> std.text.Chars
impl std.Iter<std.text.Char> for std.text.Chars
struct std.text.CharIndices { s: view str, at: u64 }
fn std.text.char_indices(s: view str) -> std.text.CharIndices
impl std.Iter<(u64, std.text.Char)> for std.text.CharIndices
type std.time.Month = u8 where self >= 1 && self <= 12
type std.time.Day = u8 where self >= 1 && self <= 31
enum std.time.Weekday { Mon, Tue, Wed, Thu, Fri, Sat, Sun }
struct std.time.Date { year: i32, month: std.time.Month, day: std.time.Day }
fn std.time.is_leap(year: i32) -> bool
fn std.time.days_in_month(year: i32, month: std.time.Month) -> u8
fn std.time.date(year: i32, month: std.time.Month, day: std.time.Day) -> std.time.Date fails { std.Malformed }
fn std.time.days_from_civil(d: std.time.Date) -> i64
const std.time.CIVIL_MIN_DAY: i64 = -784353015833
const std.time.CIVIL_MAX_DAY: i64 = 784351576776
fn std.time.civil_from_days(n: i64) -> std.time.Date requires n >= std.time.CIVIL_MIN_DAY && n <= std.time.CIVIL_MAX_DAY
fn std.time.weekday(d: std.time.Date) -> std.time.Weekday
fn std.time.add_days(d: std.time.Date, n: i64) -> std.time.Date
fn std.time.add_days_checked(d: std.time.Date, n: i64) -> Option<std.time.Date>
fn std.time.add_months(d: std.time.Date, n: i64) -> std.time.Date
fn std.time.add_months_checked(d: std.time.Date, n: i64) -> Option<std.time.Date>
struct std.time.Timestamp { ns: i64 }
fn std.time.wall_ns() -> i64 needs { std.sys.Clock }
struct std.time.Duration { ns: i64 }
struct std.time.Instant { ns: u64 }
fn std.time.seconds(n: i64) -> std.time.Duration
fn std.time.millis(n: i64) -> std.time.Duration
fn std.time.nanos(ns: u64) -> std.time.Duration
fn std.time.since(earlier: std.time.Instant, later: std.time.Instant) -> std.time.Duration
struct std.time.Timer { start_ns: u64 }
fn std.time.Timer.start() -> std.time.Timer needs { std.sys.Clock }
fn std.time.Timer.elapsed_ns(t: std.time.Timer) -> u64 needs { std.sys.Clock }
fn std.time.Timer.elapsed_ms(t: std.time.Timer) -> u64 needs { std.sys.Clock }
fn std.time.add(t: std.time.Timestamp, d: std.time.Duration) -> std.time.Timestamp fails { std.Overflow }
fn std.time.between(a: std.time.Timestamp, b: std.time.Timestamp) -> std.time.Duration
type std.time.Hour = u8 where self < 24
type std.time.Minute = u8 where self < 60
type std.time.Second = u8 where self < 60
type std.time.Nano = u32 where self < 1000000000
struct std.time.TimeOfDay { hour: std.time.Hour, minute: std.time.Minute, second: std.time.Second, nano: std.time.Nano }
struct std.time.DateTime { date: std.time.Date, time: std.time.TimeOfDay }
fn std.time.utc(t: std.time.Timestamp) -> std.time.DateTime
fn std.time.at_offset(t: std.time.Timestamp, offset: i64) -> std.time.DateTime
fn std.time.local(t: std.time.Timestamp) -> std.time.DateTime needs { std.sys.Clock } fails { std.sys.IoError }
fn std.time.sleep(d: std.time.Duration) needs { std.sys.Clock }
fn std.time.parse_date(s: str) -> std.time.Date fails { std.Malformed }
fn std.time.parse_rfc3339(s: str) -> std.time.Timestamp fails { std.Malformed }
fn std.time.weekday_short(w: std.time.Weekday) -> str
fn std.time.weekday_long(w: std.time.Weekday) -> str
fn std.time.month_short(m: std.time.Month) -> str
fn std.time.month_long(m: std.time.Month) -> str
fn std.time.push_date(mut out: str, d: std.time.Date)
fn std.time.format_date(d: std.time.Date) -> str
fn std.time.push_time(mut out: str, t: std.time.TimeOfDay)
fn std.time.format_time(t: std.time.TimeOfDay) -> str
fn std.time.push_civil(mut out: str, dt: std.time.DateTime, fmt: str)
fn std.time.format_civil(dt: std.time.DateTime, fmt: str) -> str
impl std.Show for std.time.Date
impl std.Show for std.time.TimeOfDay
impl std.Show for std.time.DateTime
fn std.time.format_datetime_utc(u: std.time.DateTime) -> str
fn std.time.format_rfc3339(t: std.time.Timestamp) -> str
impl<A: Eq, B: Eq> Eq for (A, B)
impl<A: Eq, B: Eq, C: Eq> Eq for (A, B, C)
impl<A: Eq, B: Eq, C: Eq, D: Eq> Eq for (A, B, C, D)
impl<A: Ord, B: Ord> Ord for (A, B)
impl<A: Ord, B: Ord, C: Ord> Ord for (A, B, C)
impl<A: Ord, B: Ord, C: Ord, D: Ord> Ord for (A, B, C, D)
impl<A: Hash, B: Hash> Hash for (A, B)
impl<A: Hash, B: Hash, C: Hash> Hash for (A, B, C)
impl<A: Hash, B: Hash, C: Hash, D: Hash> Hash for (A, B, C, D)
impl<A: Show, B: Show> Show for (A, B)
impl<A: Show, B: Show, C: Show> Show for (A, B, C)
impl<A: Show, B: Show, C: Show, D: Show> Show for (A, B, C, D)
impl<A: Default, B: Default> Default for (A, B)
impl<A: Default, B: Default, C: Default> Default for (A, B, C)
impl<A: Default, B: Default, C: Default, D: Default> Default for (A, B, C, D)
fn std.text.next_grapheme(s: str, at: u64) -> u64 requires at < s.len && s.is_char_boundary(at)
fn std.text.next_grapheme_bytes(bytes: [u8], at: u64) -> u64
fn std.text.cluster_in(s: str, at: u64, limit: u64) -> std.text.Cluster requires at < limit && limit <= s.len && s.is_char_boundary(at)
fn std.text.prev_grapheme(s: str, at: u64) -> u64 requires at > 0 && s.is_char_boundary(at)
fn std.text.prev_grapheme_bytes(bytes: [u8], at: u64) -> u64
fn std.text.grapheme_count(s: str) -> u64
fn std.text.char_width(c: std.text.Char) -> u64
fn std.text.grapheme_width(g: str) -> u64
fn std.text.str_width(s: str) -> u64
fn std.text.str_width_range(s: str, from: u64, to: u64) -> u64 requires from <= to && to <= s.len && s.is_char_boundary(from)
fn std.text.fold_char(c: std.text.Char) -> std.text.Char
fn std.text.lower_char(c: std.text.Char) -> std.text.Char
fn std.text.upper_char(c: std.text.Char) -> std.text.Char
fn std.text.eq_fold(a: str, b: str) -> bool
struct std.text.Cluster { end: u64, width: u64 }
fn std.text.cluster_bounded(s: str, at: u64, limit: u64) -> std.text.Cluster
fn std.text.cluster_at(s: str, at: u64) -> std.text.Cluster
fn std.text.char_start_before(s: str, at: u64) -> u64 requires at > 0 && at <= s.len && s.is_char_boundary(at)
fn std.text.scalar_at(s: str, at: u64) -> u32
fn std.text.unicode_version() -> str
fn std.text.is_whitespace(c: std.text.Char) -> bool
fn std.text.is_alphabetic(c: std.text.Char) -> bool
fn std.text.is_alphanumeric(c: std.text.Char) -> bool
struct std.url.Param { key: str, value: str }
struct std.url.Url { text: str, scheme: str, userinfo: str, host: str, port: Option<u16>, path: str, query: Option<str>, fragment: Option<str> }
struct std.url.View { text: view str, scheme: view str, userinfo: view str, host: view str, port: Option<u16>, path: view str, query: Option<view str>, fragment: Option<view str> }
struct std.url.Builder { .. }
trait std.url.ToPart
fn std.url.ToPart.write_url_part(v: Self, mut b: std.url.Builder)
fn std.url.begin(holes: u64, static_bytes: u64) -> std.url.Builder
fn std.url.Builder.lit(mut b: std.url.Builder, s: str)
fn std.url.Builder.val<T: std.url.ToPart>(mut b: std.url.Builder, v: T)
fn std.url.Builder.push_str_part(mut b: std.url.Builder, s: str)
fn std.url.Builder.push_u64_part(mut b: std.url.Builder, n: u64)
fn std.url.Builder.push_i64_part(mut b: std.url.Builder, n: i64)
fn std.url.Builder.finish(move b: std.url.Builder) -> str fails { std.Malformed }
impl std.url.ToPart for str
impl std.url.ToPart for bool
impl std.url.ToPart for u8
impl std.url.ToPart for u16
impl std.url.ToPart for u32
impl std.url.ToPart for u64
impl std.url.ToPart for i8
impl std.url.ToPart for i16
impl std.url.ToPart for i32
impl std.url.ToPart for i64
impl std.url.ToPart for std.url.Url
fn std.url.decode_component(s: str, mut text: str) fails { std.Malformed }
fn std.url.decode_segment(s: str, mut text: str) fails { std.Malformed }
fn std.url.encode_component(mut s: str, x: str)
fn std.url.encode_component_bytes(mut s: str, bytes: [u8])
fn std.url.encode_form(mut s: str, x: str)
fn std.url.encode_form_bytes(mut s: str, bytes: [u8])
fn std.url.next_param(query: str, mut at: u64) -> std.url.Param fails { NotFound, std.Malformed }
fn std.url.query_param(query: str, key: str) -> str fails { NotFound, std.Malformed }
enum std.url.QueryEncoding { Form, Percent }
fn std.url.push_query(mut s: str, key: str, value: str, encoding: std.url.QueryEncoding = .Form,)
fn std.url.push_with_query(mut s: str, base: str, key: str, value: str, encoding: std.url.QueryEncoding = .Form,)
struct std.url.IdnaOptions { verify_dns_length: bool = true, use_std3_ascii_rules: bool = false, check_hyphens: bool = true }
fn std.url.IdnaOptions.default() -> std.url.IdnaOptions
fn std.url.punycode_encode(input: str) -> str fails { std.Malformed }
fn std.url.punycode_decode(input: str) -> str fails { std.Malformed }
fn std.url.domain_to_ascii(domain: str) -> str fails { std.Malformed }
fn std.url.domain_to_ascii_with(domain: str, options: std.url.IdnaOptions) -> str fails { std.Malformed }
fn std.url.domain_to_unicode(domain: str) -> str fails { std.Malformed }
fn std.url.domain_to_unicode_with(domain: str, options: std.url.IdnaOptions) -> str fails { std.Malformed }
fn std.url.parse(s: str) -> std.url.Url from {} fails { std.Malformed }
fn std.url.parse_bytes(raw: [u8]) -> std.url.Url from {} fails { std.Malformed }
fn std.url.parse_view(s: str) -> std.url.View from { s } fails { std.Malformed }
fn std.url.resolve(base: str, reference: str) -> std.url.Url from {} fails { std.Malformed }
fn std.url.Url.resolve(base: std.url.Url, reference: str) -> std.url.Url from {} fails { std.Malformed }
fn std.url.Url.href(u: std.url.Url) -> str from {}
fn std.url.Url.username(u: std.url.Url) -> view str from { u }
fn std.url.Url.password(u: std.url.Url) -> view str from { u }
fn std.url.Url.origin(u: std.url.Url) -> str from {}
fn std.utf16.utf8_to_utf16_into(s: str, mut out: Vec<u16>)
fn std.utf16.utf8_to_utf16(s: str) -> Vec<u16>
fn std.utf16.is_high_surrogate(u: u16) -> bool
fn std.utf16.is_low_surrogate(u: u16) -> bool
fn std.utf16.surrogate_scalar(hi: u16, lo: u16) -> u32
fn std.utf16.utf16_to_utf8_strict(units: [u16]) -> str fails { std.Malformed }
fn std.utf16.utf16_to_utf8_lossy(units: [u16]) -> str
fn std.utf16.wtf8_3byte_scalar(b0: u8, b1: u8, b2: u8) -> u32
fn std.utf16.utf16_to_wtf8_into(units: [u16], mut out: Vec<u8>)
fn std.utf16.utf16_to_wtf8(units: [u16]) -> Vec<u8>
fn std.utf16.wtf8_to_utf16_into(bytes: [u8], mut out: Vec<u16>) fails { std.Malformed }
fn std.utf16.wtf8_to_utf16(bytes: [u8]) -> Vec<u16> fails { std.Malformed }
struct std.Uuid { hi: u64, lo: u64 }
const std.uuid.VARIANT: u64 = 0x8000000000000000
const std.uuid.LOW_BITS: u64 = 0x3fffffffffffffff
fn std.Uuid.nil() -> std.Uuid
fn std.Uuid.version(u: std.Uuid) -> u8
fn std.Uuid.v7_from(ms: u64, rand_a: u64, rand_b: u64) -> std.Uuid requires ms < 0x1000000000000 && rand_a < 0x1000 && rand_b <= std.uuid.LOW_BITS
fn std.Uuid.v7() -> std.Uuid needs { std.sys.Random, std.sys.Clock } fails { std.os.Errno }
fn std.Uuid.v4() -> std.Uuid needs { std.sys.Random } fails { std.os.Errno }
fn std.Uuid.after(u: std.Uuid) -> std.Uuid
struct std.uuid.Sequence { last: std.Uuid = std.Uuid.nil() }
fn std.uuid.Sequence.next(mut q: std.uuid.Sequence) -> std.Uuid needs { std.sys.Random, std.sys.Clock } fails { std.os.Errno }
fn std.Uuid.push_text(u: std.Uuid, mut s: str)
fn std.Uuid.text(u: std.Uuid) -> str
impl std.Show for std.Uuid
fn std.Uuid.parse(s: str) -> std.Uuid fails { std.Malformed }
fn std.buf.new<T: ?Discard>() -> buf<T> = @intrinsic("buf_new")
fn std.buf.filled<T>(n: u64, move x: T) -> buf<T> = @intrinsic("buf_filled")
fn std.buf.len<T: ?Discard>(b: buf<T>) -> u64 = @intrinsic("buf_len")
fn std.buf.get<T>(b: buf<T>, i: u64) -> T = @intrinsic("buf_get")
fn std.buf.set<T>(mut b: buf<T>, i: u64, move x: T) = @intrinsic("buf_set")
fn std.buf.swap<T: ?Discard>(mut b: buf<T>, i: u64, j: u64) = @intrinsic("buf_swap")
fn std.buf.push<T: ?Discard>(mut b: buf<T>, move x: T) = @intrinsic("buf_push")
fn std.buf.try_push<T: ?Discard>(mut b: buf<T>, move x: T) -> std.Result<(), T> = @intrinsic("buf_push_within_cap")
fn std.buf.one<T: ?Discard>(move x: T) -> buf<T>
fn std.buf.reserve<T: ?Discard>(mut b: buf<T>, spare: u64)
fn std.buf.pop<T: ?Discard>(mut b: buf<T>) -> T = @intrinsic("buf_pop")
fn std.buf.fill<T: std.Clone>(mut b: buf<T>, x: T)
fn std.buf.clear<T>(mut b: buf<T>)
fn std.buf.truncate<T>(mut b: buf<T>, len: u64) = @intrinsic("buf_truncate")
fn std.buf.copy_from_slice<T: std.Copy>(mut b: buf<T>, at: u64, xs: [T], from: u64, count: u64) = @intrinsic("buf_copy_bytes")
fn std.buf.copy_from_str(mut b: buf<u8>, at: u64, s: str, from: u64, count: u64) = @intrinsic("buf_copy_bytes")
fn std.buf.copy_within<T: std.Copy>(mut b: buf<T>, at: u64, from: u64, count: u64) = @intrinsic("buf_copy_bytes")
fn std.buf.slice_u8(b: buf<u8>, start: u64, end: u64) -> [u8] = @intrinsic("buf_slice")
fn std.buf.slice<T: ?Discard>(b: buf<T>, start: u64, end: u64) -> [T] = @intrinsic("buf_slice")
fn std.buf.slice_u8_mut(mut b: buf<u8>, start: u64, end: u64) -> [u8] = @intrinsic("buf_slice_mut")
fn std.buf.slice_mut<T>(mut b: buf<T>, start: u64, end: u64) -> [T] = @intrinsic("buf_slice_mut")
struct std.Vec<T> { items: buf<T> }
fn std.Vec.new<T: ?Discard>() -> std.Vec<T>
fn std.Vec.new_linear<T: ?Discard>() -> std.Vec<T>
fn std.Vec.len_linear<T: ?Discard>(v: std.Vec<T>) -> u64
fn std.Vec.is_empty_linear<T: ?Discard>(v: std.Vec<T>) -> bool
fn std.Vec.push_linear<T: ?Discard>(mut v: std.Vec<T>, move x: T)
fn std.Vec.pop_linear<T: ?Discard>(mut v: std.Vec<T>) -> T fails { std.NotFound }
fn std.Vec.view_linear<T: ?Discard>(v: std.Vec<T>) -> [T]
fn std.Vec.into_empty<T: ?Discard>(move v: std.Vec<T>) -> std.Result<(), std.Vec<T>>
fn std.Vec.drain_with<T: ?Discard>(move v: std.Vec<T>, f: (move T) -> () from { f })
fn std.Vec.with_capacity<T: ?Discard>(cap: u64) -> std.Vec<T>
fn std.Vec.reserve<T: ?Discard>(mut v: std.Vec<T>, spare: u64)
fn std.Vec.with_capacity_u8(cap: u64) -> std.Vec<u8>
fn std.Vec.reserve_u8(mut v: std.Vec<u8>, spare: u64)
fn std.Vec.with_capacity_default<T: std.Default + ?Discard>(cap: u64) -> std.Vec<T>
fn std.Vec.filled<T>(n: u64, move x: T) -> std.Vec<T>
fn std.Vec.from_fn<T>(n: u64, f: u64 -> T from { f } fails E) -> Vec<T> fails E
fn std.Vec.len<T: ?Discard>(v: std.Vec<T>) -> u64
fn std.Vec.cap<T: ?Discard>(v: std.Vec<T>) -> u64
fn std.Vec.push<T: ?Discard>(mut v: std.Vec<T>, move x: T)
fn std.Vec.try_push<T: ?Discard>(mut v: std.Vec<T>, move x: T) -> std.Result<(), T>
fn std.Vec.write_zeroed_u8(mut v: std.Vec<u8>, max_add: u64, f: (mut [u8]) -> u64 fails E) -> u64 fails E
fn std.Vec.push_bytes(mut v: std.Vec<u8>, bytes: [u8])
fn std.buf.push_le(mut b: buf<u8>, x: u64, width: u64) requires width <= 8
fn std.buf.push_str(mut b: buf<u8>, s: str)
impl<T: std.Eq + ?Discard> std.Eq for buf<T>
impl<T: std.Eq + ?Discard> std.Eq for std.Vec<T>
impl<T: std.Ord + ?Discard> std.Ord for std.Vec<T>
impl<T: std.Hash + ?Discard> std.Hash for std.Vec<T>
impl<T: std.Show + ?Discard> std.Show for std.Vec<T>
impl<T: ?Discard> std.Default for std.Vec<T>
fn std.Vec.pop<T: ?Discard>(mut v: std.Vec<T>) -> T fails { std.NotFound }
fn std.Vec.try_pop<T: ?Discard>(mut v: std.Vec<T>) -> std.Option<T>
fn std.Vec.get<T: std.Clone>(v: std.Vec<T>, i: u64) -> T fails { std.NotFound }
fn std.Vec.get_view<T>(v: std.Vec<T>, i: u64) -> std.Option<view T>
fn std.Vec.get_cloned<T: std.Clone>(v: std.Vec<T>, i: u64) -> std.Option<T>
fn std.Vec.set<T>(mut v: std.Vec<T>, i: u64, move x: T) fails { std.NotFound }
fn std.Vec.replace<T: std.Storable>(mut v: std.Vec<T>, i: u64, move x: T) -> T fails { std.NotFound }
fn std.Vec.take<T: std.Default + std.Storable + ?Discard>(mut v: std.Vec<T>, i: u64) -> T fails { std.NotFound }
fn std.Vec.swap<T: ?Discard>(mut v: std.Vec<T>, i: u64, j: u64)
fn std.Vec.index_of<T: std.Eq + ?Discard>(v: std.Vec<T>, x: T) -> u64 fails { std.NotFound }
fn std.Vec.sort<T: std.Ord>(mut v: std.Vec<T>)
fn std.Vec.contains<T: std.Eq + ?Discard>(v: std.Vec<T>, x: T) -> bool
fn std.Vec.insert<T>(mut v: std.Vec<T>, i: u64, move x: T) fails { std.NotFound }
fn std.Vec.insert_copy<T: std.Copy>(mut v: std.Vec<T>, i: u64, move x: T) fails { std.NotFound }
fn std.Vec.remove<T: ?Discard>(mut v: std.Vec<T>, i: u64) -> T fails { std.NotFound }
fn std.Vec.try_remove<T: ?Discard>(mut v: std.Vec<T>, i: u64) -> std.Option<T>
fn std.Vec.remove_copy<T: std.Copy>(mut v: std.Vec<T>, i: u64) -> T fails { std.NotFound }
fn std.Vec.swap_remove<T: ?Discard>(mut v: std.Vec<T>, i: u64) -> T fails { std.NotFound }
fn std.Vec.clear<T>(mut v: std.Vec<T>)
fn std.Vec.truncate<T>(mut v: std.Vec<T>, len: u64)
fn std.Vec.append_cloned<T: std.Clone>(mut v: std.Vec<T>, more: std.Vec<T>)
fn std.Vec.append_copy<T: std.Copy>(mut v: std.Vec<T>, more: std.Vec<T>)
fn std.Vec.copy_within<T: std.Copy>(mut v: std.Vec<T>, at: u64, from: u64, count: u64) requires at <= v.len() && count <= v.len() - at && from <= v.len() && count <= v.len() - from
fn std.Vec.slice<T: std.Clone>(v: std.Vec<T>, from: u64, to: u64) -> std.Vec<T>
fn std.Vec.slice_mut<T>(mut v: std.Vec<T>, from: u64, to: u64) -> [T]
fn std.Vec.drop_front<T>(mut v: std.Vec<T>, n: u64)
fn std.Vec.binary_search<T: std.Ord + ?Discard>(v: std.Vec<T>, x: T) -> u64 fails { std.NotFound }
fn std.Vec.sort_by<T>(mut v: std.Vec<T>, cmp: (T, T) -> std.Ordering fails E) fails E
fn std.Vec.sort_unstable<T: std.Ord>(mut v: std.Vec<T>)
fn std.Vec.sort_unstable_by<T>(mut v: std.Vec<T>, cmp: (T, T) -> std.Ordering fails E) fails E
fn std.Vec.dedup<T: std.Eq>(mut v: std.Vec<T>)
fn std.Vec.retain<T>(mut v: std.Vec<T>, keep: T -> bool fails E) fails E
fn std.Vec.dedup_by<T>(mut v: std.Vec<T>, same: (T, T) -> bool fails E) fails E
fn std.Vec.reverse<T: ?Discard>(mut v: std.Vec<T>)
fn std.Vec.for_each<T: ?Discard>(v: std.Vec<T>, f: (T) -> ())
fn std.Vec.fold<T: ?Discard, U>(v: std.Vec<T>, move init: U, f: (U, T) -> U from { f }) -> U
fn std.Vec.map<T: ?Discard, U: ?Discard>(v: std.Vec<T>, f: T -> U from { f }) -> std.Vec<U>
fn std.Vec.filter<T: std.Clone>(v: std.Vec<T>, keep: (T) -> bool) -> std.Vec<T>
fn std.Vec.find_index<T: ?Discard>(v: std.Vec<T>, pred: (T) -> bool) -> std.Option<u64>
fn std.Vec.insert_top_k<T>(mut v: std.Vec<T>, move cand: T, limit: u64, beats: (T, T) -> bool)
struct std.VecDeque<T> { .. }
fn std.VecDeque.new<T>() -> std.VecDeque<T>
fn std.VecDeque.with_capacity<T>(n: u64) -> std.VecDeque<T>
fn std.VecDeque.len<T>(d: std.VecDeque<T>) -> u64
fn std.VecDeque.is_empty<T>(d: std.VecDeque<T>) -> bool
fn std.VecDeque.capacity<T>(d: std.VecDeque<T>) -> u64
fn std.VecDeque.push_back<T>(mut d: std.VecDeque<T>, move x: T)
fn std.VecDeque.push_front<T>(mut d: std.VecDeque<T>, move x: T)
fn std.VecDeque.pop_back<T>(mut d: std.VecDeque<T>) -> Option<T>
fn std.VecDeque.pop_front<T>(mut d: std.VecDeque<T>) -> Option<T>
fn std.VecDeque.front<T>(d: std.VecDeque<T>) -> Option<view T>
fn std.VecDeque.back<T>(d: std.VecDeque<T>) -> Option<view T>
fn std.VecDeque.get<T>(d: std.VecDeque<T>, idx: u64) -> Option<view T>
fn std.VecDeque.clear<T>(mut d: std.VecDeque<T>)
impl<T> std.Default for std.VecDeque<T>
fn std.Vec.any<T: ?Discard>(v: Vec<T>, pred: T -> bool) -> bool
fn std.Vec.all<T: ?Discard>(v: Vec<T>, pred: T -> bool) -> bool
fn std.Vec.find<T: std.Clone>(v: Vec<T>, pred: T -> bool) -> Option<T>
fn std.Vec.count<T: ?Discard>(v: Vec<T>, pred: T -> bool) -> u64
fn std.Vec.is_empty<T: ?Discard>(v: Vec<T>) -> bool
fn std.Vec.extend<T, I: std.Iter<T>>(mut v: Vec<T>, move it: I)
fn std.Vec.sort_u64(mut v: Vec<u64>)
fn std.Vec.append_move<T>(mut v: Vec<T>, move more: Vec<T>)
struct std.IdSet { .. }
const std.IdSet.DEFAULT_CAP: u32 = 4096u32
fn std.IdSet.new() -> std.IdSet
fn std.IdSet.with_dense_cap(cap: u32) -> std.IdSet
fn std.IdSet.contains(s: std.IdSet, id: u32) -> bool
fn std.IdSet.insert(mut s: std.IdSet, id: u32) -> bool
fn std.IdSet.remove(mut s: std.IdSet, id: u32) -> bool
fn std.IdSet.len(s: std.IdSet) -> u64
fn std.IdSet.is_empty(s: std.IdSet) -> bool
fn std.IdSet.clear(mut s: std.IdSet)
impl std.Default for std.IdSet
struct std.Worklist { .. }
fn std.Worklist.new() -> std.Worklist
fn std.Worklist.with_capacity(cap: u64) -> std.Worklist
fn std.Worklist.push(mut w: std.Worklist, id: u64) -> bool
fn std.Worklist.pop(mut w: std.Worklist) -> std.Option<u64>
fn std.Worklist.has_seen(w: std.Worklist, id: u64) -> bool
fn std.Worklist.mark_seen(mut w: std.Worklist, id: u64) -> bool
fn std.Worklist.len(w: std.Worklist) -> u64
fn std.Worklist.seen_len(w: std.Worklist) -> u64
fn std.Worklist.is_empty(w: std.Worklist) -> bool
fn std.Worklist.clear(mut w: std.Worklist)
impl std.Default for std.Worklist
enum ws.Severity { Error, Warning, Advice }
enum ws.Stage { Load, Sig, Check, Contract, Expand, Access, Lower, Solve, Lint }
struct ws.FileSpan { file: Option<str> = .None, byte_lo: Option<u32> = .None, byte_hi: Option<u32> = .None, line: Option<u32> = .None, col: Option<u32> = .None, snippet: Option<str> = .None }
struct ws.Diagnostic { code: str, stage: Stage, severity: Severity = .Error, symbol: Option<str> = .None, message: str, span: Option<FileSpan> = .None, notes: Vec<str> = [], fix: Option<str> = .None, blocked_callers: u32 = 0 }
struct ws.LocalVal { name: str, value: str }
struct ws.TraceFrame { symbol: str, span: Option<FileSpan> = .None, locals: Vec<LocalVal> = [] }
enum ws.TraceKind { Step, Branch { to_bb: u32 }, Call, Return }
struct ws.TraceStep { step: u64, kind: TraceKind, symbol: str, span: Option<FileSpan> = .None }
