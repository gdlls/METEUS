//! Compact SNBT output (`{a:1b,b:"x"}`) for logs and test failures.

use crate::tag::{Compound, Tag};
use std::fmt::{self, Write};

fn bare_key(k: &str) -> bool {
    !k.is_empty()
        && k.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'+'))
}

fn quoted(s: &str, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_char('"')?;
    for c in s.chars() {
        match c {
            '"' => f.write_str("\\\"")?,
            '\\' => f.write_str("\\\\")?,
            '\n' => f.write_str("\\n")?,
            c => f.write_char(c)?,
        }
    }
    f.write_char('"')
}

fn compound(c: &Compound, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_char('{')?;
    for (i, (k, v)) in c.iter().enumerate() {
        if i > 0 {
            f.write_char(',')?;
        }
        if bare_key(k) {
            f.write_str(k)?;
        } else {
            quoted(k, f)?;
        }
        write!(f, ":{v}")?;
    }
    f.write_char('}')
}

fn array<T: fmt::Display>(prefix: &str, suffix: &str, v: &[T], f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "[{prefix};")?;
    for (i, x) in v.iter().enumerate() {
        if i > 0 {
            f.write_char(',')?;
        }
        write!(f, "{x}{suffix}")?;
    }
    f.write_char(']')
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Tag::Byte(v) => write!(f, "{v}b"),
            Tag::Short(v) => write!(f, "{v}s"),
            Tag::Int(v) => write!(f, "{v}"),
            Tag::Long(v) => write!(f, "{v}L"),
            Tag::Float(v) => write!(f, "{v}f"),
            Tag::Double(v) => write!(f, "{v}d"),
            Tag::ByteArray(v) => array("B", "b", v, f),
            Tag::String(s) => quoted(s, f),
            Tag::List(l) => {
                f.write_char('[')?;
                for (i, t) in l.iter().enumerate() {
                    if i > 0 {
                        f.write_char(',')?;
                    }
                    write!(f, "{t}")?;
                }
                f.write_char(']')
            }
            Tag::Compound(c) => compound(c, f),
            Tag::IntArray(v) => array("I", "", v, f),
            Tag::LongArray(v) => array("L", "L", v, f),
        }
    }
}

impl fmt::Display for Compound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        compound(self, f)
    }
}
