use std::fmt;

/// A namespaced identifier (`minecraft:stone`), validated like vanilla `Identifier`.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Identifier {
    /// Full text `namespace:path`.
    full: Box<str>,
    /// Byte index of the ':' separator.
    colon: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdentifierError(pub String);

impl fmt::Display for IdentifierError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid identifier: {:?}", self.0)
    }
}

impl std::error::Error for IdentifierError {}

fn valid_namespace_char(c: u8) -> bool {
    matches!(c, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-' | b'.')
}

fn valid_path_char(c: u8) -> bool {
    valid_namespace_char(c) || c == b'/'
}

impl Identifier {
    /// Parses `ns:path` or `path` (namespace `minecraft`).
    pub fn parse(text: &str) -> Result<Self, IdentifierError> {
        let (ns, path) = match text.split_once(':') {
            Some((ns, path)) => (if ns.is_empty() { "minecraft" } else { ns }, path),
            None => ("minecraft", text),
        };
        Self::new(ns, path)
    }

    pub fn new(namespace: &str, path: &str) -> Result<Self, IdentifierError> {
        let ok = namespace.bytes().all(valid_namespace_char)
            && path.bytes().all(valid_path_char)
            && !namespace.is_empty()
            && namespace.len() < u16::MAX as usize;
        if !ok {
            return Err(IdentifierError(format!("{namespace}:{path}")));
        }
        let full = format!("{namespace}:{path}").into_boxed_str();
        Ok(Self {
            full,
            colon: namespace.len() as u16,
        })
    }

    pub fn minecraft(path: &str) -> Self {
        Self::new("minecraft", path).expect("invalid minecraft identifier")
    }

    pub fn namespace(&self) -> &str {
        &self.full[..self.colon as usize]
    }

    pub fn path(&self) -> &str {
        &self.full[self.colon as usize + 1..]
    }

    pub fn as_str(&self) -> &str {
        &self.full
    }
}

impl fmt::Display for Identifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.full)
    }
}

impl fmt::Debug for Identifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Identifier({})", self.full)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_forms() {
        let a = Identifier::parse("stone").unwrap();
        assert_eq!(a.as_str(), "minecraft:stone");
        let b = Identifier::parse("meteus:oracle").unwrap();
        assert_eq!((b.namespace(), b.path()), ("meteus", "oracle"));
        assert_eq!(Identifier::parse(":stone").unwrap(), a);
        assert!(Identifier::parse("Stone").is_err());
        assert!(Identifier::parse("a:b:c").is_err());
        assert!(Identifier::parse("worldgen/biome").is_ok());
    }
}
