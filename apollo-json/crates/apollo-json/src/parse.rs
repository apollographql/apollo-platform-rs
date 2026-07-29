//! Iterative JSON parser.
//!
//! A single pass over the input with an explicit container stack — never
//! recursive, so nesting depth is bounded by [`ParseOptions`], not the thread
//! stack. Leaf scalars are recorded as spans into the input; strings and
//! escapes are validated here so lazy access cannot fail later.
//!
//! Container children accumulate in reusable scratch stacks (one for array
//! children, one for object entries); when a container closes, its tail range
//! is copied into an arena slab and the scratch truncates. A parse therefore
//! performs no per-container heap allocation — heap traffic is the arena's
//! fixed-size chunks plus the handful of scratch buffers.

use std::borrow::Cow;
use std::collections::HashMap;

use crate::arena::{Arena, estimate_nodes};
use crate::error::JsonError;
use crate::node::{Child, Entry, KeyRef, Node, NodeId, Span};
use crate::options::ParseOptions;

pub(crate) struct Parsed {
    pub(crate) arena: Arena,
    pub(crate) root: NodeId,
}

pub(crate) fn parse(input: Vec<u8>, options: &ParseOptions) -> Result<Parsed, JsonError> {
    // Spans are u32 offsets; the arena cap keeps inputs within range.
    let effective_cap = options.max_arena_bytes.min(u32::MAX as usize);
    if input.len() > effective_cap {
        return Err(JsonError::ArenaLimitExceeded {
            limit: options.max_arena_bytes,
        });
    }
    // Validate UTF-8 once for the whole input. Every string span is then
    // guaranteed valid: quotes are ASCII, so a span boundary can never fall
    // inside a multi-byte character. Bytes outside strings are constrained
    // to ASCII by the grammar anyway.
    if simdutf8::basic::from_utf8(&input).is_err() {
        let offset = simdutf8::compat::from_utf8(&input)
            .expect_err("basic validation already failed")
            .valid_up_to();
        return Err(JsonError::Syntax {
            offset,
            reason: "invalid UTF-8",
        });
    }
    let mut parser = Parser {
        input: &input,
        pos: 0,
        arena: Arena::new(Box::default(), estimate_nodes(input.len())),
        stack: Vec::new(),
        child_scratch: Vec::new(),
        entry_scratch: Vec::new(),
        hash_scratch: Vec::new(),
        max_depth: options.max_depth,
        max_bytes: effective_cap,
    };
    let root = parser.parse_document()?;
    let root = root.as_local().expect("parse only creates local nodes");
    let mut arena = parser.arena;
    arena.set_input(input.into_boxed_slice());
    Ok(Parsed { arena, root })
}

/// Object width at which duplicate-key detection switches from a linear
/// hash scan to a hashed index; the scan is quadratic in object width.
const INDEX_THRESHOLD: usize = 32;

enum Frame<'a> {
    /// An open array; children from `start` in the child scratch belong to
    /// it.
    Array { start: usize },
    /// An open object; entries (and their key hashes) from `start` in the
    /// entry scratch belong to it.
    Object {
        start: usize,
        /// Unescaped key text to entry offset (relative to `start`), built
        /// once the object grows past [`INDEX_THRESHOLD`].
        index: Option<HashMap<Cow<'a, [u8]>, u32>>,
        /// The key parsed for the value currently being read.
        pending: Option<KeyRef>,
    },
}

struct Parser<'a> {
    input: &'a [u8],
    pos: usize,
    arena: Arena,
    stack: Vec<Frame<'a>>,
    /// Children of every open array, contiguous per frame.
    child_scratch: Vec<Child>,
    /// Entries of every open object, contiguous per frame.
    entry_scratch: Vec<Entry>,
    /// Unescaped-key hashes parallel to `entry_scratch`.
    hash_scratch: Vec<u64>,
    max_depth: usize,
    max_bytes: usize,
}

impl Parser<'_> {
    fn parse_document(&mut self) -> Result<Child, JsonError> {
        let root = self.parse_value()?;
        self.skip_ws();
        if self.pos != self.input.len() {
            return Err(self.syntax("trailing characters after the document"));
        }
        Ok(root)
    }

    /// The main loop: reads one value, then attaches it to the enclosing
    /// container and unwinds any containers that close.
    fn parse_value(&mut self) -> Result<Child, JsonError> {
        'value: loop {
            self.skip_ws();
            let mut completed = match self.peek()? {
                b'{' => {
                    self.pos += 1;
                    self.check_depth()?;
                    self.skip_ws();
                    if self.peek()? == b'}' {
                        self.pos += 1;
                        self.push(Node::Object(crate::slab::SlabRef::EMPTY))?
                    } else {
                        let pending = Some(self.parse_key()?);
                        self.stack.push(Frame::Object {
                            start: self.entry_scratch.len(),
                            index: None,
                            pending,
                        });
                        continue 'value;
                    }
                }
                b'[' => {
                    self.pos += 1;
                    self.check_depth()?;
                    self.skip_ws();
                    if self.peek()? == b']' {
                        self.pos += 1;
                        self.push(Node::Array(crate::slab::SlabRef::EMPTY))?
                    } else {
                        self.stack.push(Frame::Array {
                            start: self.child_scratch.len(),
                        });
                        continue 'value;
                    }
                }
                b'"' => {
                    let (span, escaped) = self.scan_string()?;
                    self.push(Node::String { span, escaped })?
                }
                b'-' | b'0'..=b'9' => {
                    let span = self.scan_number()?;
                    self.push(Node::Number(span))?
                }
                b't' => {
                    self.expect_literal(b"true")?;
                    self.push(Node::Bool(true))?
                }
                b'f' => {
                    self.expect_literal(b"false")?;
                    self.push(Node::Bool(false))?
                }
                b'n' => {
                    self.expect_literal(b"null")?;
                    self.push(Node::Null)?
                }
                _ => return Err(self.syntax("expected a JSON value")),
            };

            loop {
                if self.stack.is_empty() {
                    return Ok(completed);
                }
                let in_object = {
                    let input = self.input;
                    match self.stack.last_mut().expect("stack checked non-empty") {
                        Frame::Array { .. } => {
                            self.child_scratch.push(completed);
                            false
                        }
                        Frame::Object {
                            start,
                            index,
                            pending,
                        } => {
                            let key = pending.take().expect("a value always follows a key");
                            insert_entry(
                                input,
                                &mut self.entry_scratch,
                                &mut self.hash_scratch,
                                *start,
                                index,
                                key,
                                completed,
                            );
                            true
                        }
                    }
                };
                self.skip_ws();
                match (self.next()?, in_object) {
                    (b',', false) => continue 'value,
                    (b',', true) => {
                        self.skip_ws();
                        let key = self.parse_key()?;
                        let Some(Frame::Object { pending, .. }) = self.stack.last_mut() else {
                            unreachable!("top frame is an object");
                        };
                        *pending = Some(key);
                        continue 'value;
                    }
                    (b']', false) => {
                        let Some(Frame::Array { start }) = self.stack.pop() else {
                            unreachable!("top frame is an array");
                        };
                        let slab = self.arena.alloc_children(&self.child_scratch[start..]);
                        self.child_scratch.truncate(start);
                        completed = self.push(Node::Array(slab))?;
                    }
                    (b'}', true) => {
                        let Some(Frame::Object { start, .. }) = self.stack.pop() else {
                            unreachable!("top frame is an object");
                        };
                        let slab = self.arena.alloc_entries(&self.entry_scratch[start..]);
                        self.entry_scratch.truncate(start);
                        self.hash_scratch.truncate(start);
                        completed = self.push(Node::Object(slab))?;
                    }
                    (_, false) => return Err(self.syntax_before("expected ',' or ']'")),
                    (_, true) => return Err(self.syntax_before("expected ',' or '}'")),
                }
            }
        }
    }

    /// Parses `"key" ws :` with the cursor on the opening quote.
    fn parse_key(&mut self) -> Result<KeyRef, JsonError> {
        if self.peek()? != b'"' {
            return Err(self.syntax("expected an object key"));
        }
        let (span, escaped) = self.scan_string()?;
        self.skip_ws();
        if self.next()? != b':' {
            return Err(self.syntax_before("expected ':' after object key"));
        }
        Ok(KeyRef::Span { span, escaped })
    }

    /// Scans a string with the cursor on the opening quote, returning the
    /// content span (escapes intact) and whether it contains any.
    ///
    /// The vectorized scanner classifies quote / escape / control bytes in
    /// one pass; short strings resolve in a single vector block. UTF-8 was
    /// validated for the whole input up front.
    fn scan_string(&mut self) -> Result<(Span, bool), JsonError> {
        self.pos += 1;
        let start = self.pos;
        let mut escaped = false;
        loop {
            match crate::simd::scan_string_content(&self.input[self.pos..]) {
                crate::simd::StringScan::Quote(i) => {
                    self.pos += i;
                    break;
                }
                crate::simd::StringScan::Escape(i) => {
                    escaped = true;
                    self.pos += i + 1;
                    self.scan_escape()?;
                }
                crate::simd::StringScan::Control(i) => {
                    self.pos += i;
                    return Err(self.syntax("unescaped control character in string"));
                }
                crate::simd::StringScan::End => {
                    self.pos = self.input.len();
                    return Err(self.syntax("unterminated string"));
                }
            }
        }
        let span = Span {
            start: u32::try_from(start).expect("input within span range"),
            len: u32::try_from(self.pos - start).expect("input within span range"),
        };
        self.pos += 1;
        Ok((span, escaped))
    }

    /// Validates one escape sequence with the cursor on the byte after `\`.
    fn scan_escape(&mut self) -> Result<(), JsonError> {
        match self.next()? {
            b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => Ok(()),
            b'u' => {
                let unit = self.scan_hex4()?;
                if (0xDC00..0xE000).contains(&unit) {
                    return Err(self.syntax("unpaired surrogate escape"));
                }
                if (0xD800..0xDC00).contains(&unit) {
                    if self.next()? != b'\\' || self.next()? != b'u' {
                        return Err(self.syntax("unpaired surrogate escape"));
                    }
                    let low = self.scan_hex4()?;
                    if !(0xDC00..0xE000).contains(&low) {
                        return Err(self.syntax("unpaired surrogate escape"));
                    }
                }
                Ok(())
            }
            _ => Err(self.syntax_before("invalid escape sequence")),
        }
    }

    fn scan_hex4(&mut self) -> Result<u32, JsonError> {
        let mut unit = 0u32;
        for _ in 0..4 {
            let digit = (self.next()? as char)
                .to_digit(16)
                .ok_or_else(|| self.syntax_before("invalid \\u escape"))?;
            unit = unit * 16 + digit;
        }
        Ok(unit)
    }

    /// Scans a number literal, validating the JSON grammar without decoding.
    fn scan_number(&mut self) -> Result<Span, JsonError> {
        let start = self.pos;
        if self.input[self.pos] == b'-' {
            self.pos += 1;
        }
        match self.input.get(self.pos) {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => self.skip_digits(),
            _ => return Err(self.syntax("invalid number")),
        }
        if self.input.get(self.pos) == Some(&b'.') {
            self.pos += 1;
            if !matches!(self.input.get(self.pos), Some(b'0'..=b'9')) {
                return Err(self.syntax("expected digits after decimal point"));
            }
            self.skip_digits();
        }
        if matches!(self.input.get(self.pos), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.input.get(self.pos), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.input.get(self.pos), Some(b'0'..=b'9')) {
                return Err(self.syntax("expected digits in exponent"));
            }
            self.skip_digits();
        }
        Ok(Span {
            start: u32::try_from(start).expect("input within span range"),
            len: u32::try_from(self.pos - start).expect("input within span range"),
        })
    }

    /// Advances past a digit run. The scalar loop handles the short runs
    /// that dominate real documents; a run reaching eight digits falls
    /// through to the word-at-a-time loop.
    #[inline]
    fn skip_digits(&mut self) {
        let start = self.pos;
        while matches!(self.input.get(self.pos), Some(b'0'..=b'9')) {
            self.pos += 1;
            if self.pos - start == 8 {
                self.skip_digits_run();
                return;
            }
        }
    }

    /// SWAR continuation for long digit runs; the scalar tail re-checks from
    /// the first flagged byte, so the conservative carry behavior of the
    /// word trick cannot skip a non-digit.
    #[inline(never)]
    fn skip_digits_run(&mut self) {
        while self.pos + 8 <= self.input.len() {
            let chunk = u64::from_le_bytes(
                self.input[self.pos..self.pos + 8]
                    .try_into()
                    .expect("slice is eight bytes"),
            );
            // Digits become 0x00..=0x09; adding 0x76 sets a byte's high bit
            // for values above 9 (carries between bytes only over-flag).
            let x = chunk ^ 0x3030_3030_3030_3030;
            let non_digit = (x.wrapping_add(0x7676_7676_7676_7676) | x) & 0x8080_8080_8080_8080;
            if non_digit == 0 {
                self.pos += 8;
                continue;
            }
            self.pos += (non_digit.trailing_zeros() / 8) as usize;
            break;
        }
        while matches!(self.input.get(self.pos), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
    }

    fn expect_literal(&mut self, literal: &'static [u8]) -> Result<(), JsonError> {
        if self.input[self.pos..].starts_with(literal) {
            self.pos += literal.len();
            Ok(())
        } else {
            Err(self.syntax("invalid literal"))
        }
    }

    fn check_depth(&self) -> Result<(), JsonError> {
        if self.stack.len() + 1 > self.max_depth {
            Err(JsonError::DepthLimitExceeded {
                limit: self.max_depth,
            })
        } else {
            Ok(())
        }
    }

    fn push(&mut self, node: Node) -> Result<Child, JsonError> {
        let id = self.arena.push_node(node);
        if self.arena.bytes() + self.input.len() > self.max_bytes {
            return Err(JsonError::ArenaLimitExceeded {
                limit: self.max_bytes,
            });
        }
        Ok(Child::local(id))
    }

    /// Advances past whitespace. Minified traffic almost never has any, so
    /// the check stays small enough to inline; runs are handled by the
    /// word-at-a-time slow path.
    #[inline]
    fn skip_ws(&mut self) {
        if matches!(self.input.get(self.pos), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.skip_ws_run();
        }
    }

    /// Skips a whitespace run eight bytes at a time (SWAR), with a scalar
    /// tail. The per-byte flags of `zero_bytes` are exact, so the computed
    /// stop position needs no re-check.
    #[inline(never)]
    fn skip_ws_run(&mut self) {
        self.pos += 1;
        const HIGH: u64 = 0x8080_8080_8080_8080;
        while self.pos + 8 <= self.input.len() {
            let chunk = u64::from_le_bytes(
                self.input[self.pos..self.pos + 8]
                    .try_into()
                    .expect("slice is eight bytes"),
            );
            let ws = zero_bytes(chunk ^ 0x2020_2020_2020_2020)
                | zero_bytes(chunk ^ 0x0909_0909_0909_0909)
                | zero_bytes(chunk ^ 0x0A0A_0A0A_0A0A_0A0A)
                | zero_bytes(chunk ^ 0x0D0D_0D0D_0D0D_0D0D);
            if ws == HIGH {
                self.pos += 8;
                continue;
            }
            self.pos += ((ws ^ HIGH).trailing_zeros() / 8) as usize;
            return;
        }
        while matches!(self.input.get(self.pos), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Result<u8, JsonError> {
        self.input.get(self.pos).copied().ok_or(JsonError::Syntax {
            offset: self.pos,
            reason: "unexpected end of input",
        })
    }

    fn next(&mut self) -> Result<u8, JsonError> {
        let b = self.peek()?;
        self.pos += 1;
        Ok(b)
    }

    fn syntax(&self, reason: &'static str) -> JsonError {
        JsonError::Syntax {
            offset: self.pos,
            reason,
        }
    }

    /// Syntax error pointing at the byte just consumed.
    fn syntax_before(&self, reason: &'static str) -> JsonError {
        JsonError::Syntax {
            offset: self.pos.saturating_sub(1),
            reason,
        }
    }
}

/// Appends an object entry to the scratch tail beginning at `start`, giving
/// duplicate keys `serde_json` `preserve_order` semantics: the first
/// occurrence keeps its position and spelling, the last value wins.
fn insert_entry<'a>(
    input: &'a [u8],
    entries: &mut Vec<Entry>,
    hashes: &mut Vec<u64>,
    start: usize,
    index: &mut Option<HashMap<Cow<'a, [u8]>, u32>>,
    key: KeyRef,
    child: Child,
) {
    if let Some(map) = index {
        match map.entry(key_bytes(input, key)) {
            std::collections::hash_map::Entry::Occupied(slot) => {
                entries[start + *slot.get() as usize].child = child;
            }
            std::collections::hash_map::Entry::Vacant(slot) => {
                let offset = entries.len() - start;
                slot.insert(u32::try_from(offset).expect("entry count within range"));
                entries.push(Entry { key, child });
                hashes.push(0);
            }
        }
        return;
    }
    let hash = key_hash(input, key);
    for (i, &existing) in hashes[start..].iter().enumerate() {
        if existing == hash && keys_equal(input, entries[start + i].key, key) {
            entries[start + i].child = child;
            return;
        }
    }
    hashes.push(hash);
    entries.push(Entry { key, child });
    if entries.len() - start >= INDEX_THRESHOLD {
        *index = Some(
            entries[start..]
                .iter()
                .enumerate()
                .map(|(i, entry)| {
                    (
                        key_bytes(input, entry.key),
                        u32::try_from(i).expect("entry count within range"),
                    )
                })
                .collect(),
        );
    }
}

/// The key's unescaped text, borrowing the input where possible. Parse-time
/// keys are always spans into the input.
fn key_bytes<'a>(input: &'a [u8], key: KeyRef) -> Cow<'a, [u8]> {
    match key {
        KeyRef::Span {
            span,
            escaped: false,
        } => Cow::Borrowed(span.slice(input)),
        KeyRef::Span {
            span,
            escaped: true,
        } => Cow::Owned(crate::text::unescape(span.slice(input)).into_bytes()),
        KeyRef::Owned(_) => unreachable!("parse only creates span keys"),
    }
}

fn keys_equal(input: &[u8], a: KeyRef, b: KeyRef) -> bool {
    match (key_raw(input, a), key_raw(input, b)) {
        ((a, false), (b, false)) => a == b,
        _ => key_bytes(input, a) == key_bytes(input, b),
    }
}

fn key_raw(input: &[u8], key: KeyRef) -> (&[u8], bool) {
    match key {
        KeyRef::Span { span, escaped } => (span.slice(input), escaped),
        KeyRef::Owned(_) => unreachable!("parse only creates span keys"),
    }
}

fn key_hash(input: &[u8], key: KeyRef) -> u64 {
    let (raw, escaped) = key_raw(input, key);
    if escaped {
        fnv(&key_bytes(input, key))
    } else {
        fnv(raw)
    }
}

/// 0x80 in each byte of `v` that is zero, 0x00 elsewhere. Exact per byte:
/// `(v & 0x7F) + 0x7F` cannot carry across byte lanes.
#[inline]
fn zero_bytes(v: u64) -> u64 {
    const LOW7: u64 = 0x7F7F_7F7F_7F7F_7F7F;
    !(((v & LOW7) + LOW7) | v | LOW7)
}

fn fnv(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}
