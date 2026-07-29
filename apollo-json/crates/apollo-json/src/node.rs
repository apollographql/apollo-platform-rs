//! In-arena node representation.
//!
//! Leaf scalars keep their original byte span into the arena-owned input, so
//! serialization can emit them verbatim and numbers/strings decode lazily on
//! access. Values created by mutation or conversion carry their text inline
//! as owned strings instead.

use std::borrow::Cow;

use crate::arena::ForeignId;

/// Index of a node within its arena.
pub(crate) type NodeId = u32;

/// Byte range into the arena-owned input.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Span {
    pub(crate) start: u32,
    pub(crate) len: u32,
}

impl Span {
    pub(crate) fn slice<'a>(&self, input: &'a [u8]) -> &'a [u8] {
        &input[self.start as usize..(self.start + self.len) as usize]
    }
}

/// A container child slot: either a node in the same arena or an entry in the
/// arena's foreign-reference table (cross-document sharing).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Child(u32);

const FOREIGN_BIT: u32 = 1 << 31;

impl Child {
    pub(crate) fn local(id: NodeId) -> Self {
        debug_assert!(id & FOREIGN_BIT == 0, "node index overflow");
        Child(id)
    }

    pub(crate) fn foreign(id: ForeignId) -> Self {
        debug_assert!(id & FOREIGN_BIT == 0, "foreign index overflow");
        Child(id | FOREIGN_BIT)
    }

    pub(crate) fn as_local(self) -> Option<NodeId> {
        (self.0 & FOREIGN_BIT == 0).then_some(self.0)
    }

    pub(crate) fn as_foreign(self) -> Option<ForeignId> {
        (self.0 & FOREIGN_BIT != 0).then_some(self.0 & !FOREIGN_BIT)
    }
}

/// An object member key. Parsed keys keep their original (possibly escaped)
/// span; keys introduced by mutation are owned, unescaped text.
#[derive(Debug)]
pub(crate) enum Key {
    Span { span: Span, escaped: bool },
    Owned(Box<str>),
}

impl Key {
    /// The key's stored bytes and whether they contain escape sequences.
    pub(crate) fn raw<'a>(&'a self, input: &'a [u8]) -> (&'a [u8], bool) {
        match self {
            Key::Span { span, escaped } => (span.slice(input), *escaped),
            Key::Owned(text) => (text.as_bytes(), false),
        }
    }

    /// The key's logical (unescaped) text.
    pub(crate) fn unescaped<'a>(&'a self, input: &'a [u8]) -> Cow<'a, str> {
        match self {
            Key::Span {
                span,
                escaped: false,
            } => Cow::Borrowed(std::str::from_utf8(span.slice(input)).expect("validated at parse")),
            Key::Span {
                span,
                escaped: true,
            } => Cow::Owned(crate::text::unescape(span.slice(input))),
            Key::Owned(text) => Cow::Borrowed(text),
        }
    }

    /// Compares the key's logical text to `other`.
    pub(crate) fn matches_str(&self, input: &[u8], other: &str) -> bool {
        match self {
            Key::Span {
                span,
                escaped: false,
            } => span.slice(input) == other.as_bytes(),
            Key::Span {
                span,
                escaped: true,
            } => crate::text::unescape(span.slice(input)) == other,
            Key::Owned(text) => &**text == other,
        }
    }

    /// Compares two keys by logical text, each resolved against its own
    /// arena's input.
    pub(crate) fn matches_key(&self, input: &[u8], other: &Key, other_input: &[u8]) -> bool {
        match (self.raw(input), other.raw(other_input)) {
            ((a, false), (b, false)) => a == b,
            _ => self.unescaped(input) == other.unescaped(other_input),
        }
    }
}

/// One object member.
pub(crate) type Entry = (Key, Child);

/// A JSON value in the arena.
#[derive(Debug)]
pub(crate) enum Node {
    Null,
    Bool(bool),
    /// Number kept as its literal input span; parsed lazily on access.
    Number(Span),
    /// Number created by mutation/conversion; the string is the literal text.
    OwnedNumber(Box<str>),
    /// String kept as its original content span (escapes intact); unescaped
    /// lazily on access.
    String {
        span: Span,
        escaped: bool,
    },
    /// String created by mutation/conversion; unescaped text, re-escaped on
    /// serialize.
    OwnedString(Box<str>),
    Array(Vec<Child>),
    Object(Vec<Entry>),
}
