/// A supported protocol version. Ordering follows release order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ProtocolVersion {
    /// 1.20.3 / 1.20.4
    V765,
    /// 1.20.5 / 1.20.6
    V766,
    /// 1.21 / 1.21.1
    V767,
    /// 1.21.2 / 1.21.3
    V768,
    /// 1.21.4
    V769,
    /// 1.21.5
    V770,
    /// 1.21.6
    V771,
    /// 1.21.7 / 1.21.8
    V772,
    /// 1.21.9 / 1.21.10
    V773,
    /// 1.21.11
    V774,
}

impl ProtocolVersion {
    pub const ALL: [ProtocolVersion; 10] = [
        Self::V765,
        Self::V766,
        Self::V767,
        Self::V768,
        Self::V769,
        Self::V770,
        Self::V771,
        Self::V772,
        Self::V773,
        Self::V774,
    ];
    pub const LATEST: ProtocolVersion = Self::V774;
    pub const OLDEST: ProtocolVersion = Self::V765;

    pub fn from_number(n: i32) -> Option<Self> {
        (765..=774).contains(&n).then(|| Self::ALL[(n - 765) as usize])
    }

    /// Wire protocol number (765..=774).
    pub fn number(self) -> i32 {
        765 + self as i32
    }

    /// Index 0..10, used by generated per-version tables.
    pub fn index(self) -> usize {
        self as usize
    }

    /// Release names, as shown in the server list.
    pub fn release_name(self) -> &'static str {
        match self {
            Self::V765 => "1.20.4",
            Self::V766 => "1.20.6",
            Self::V767 => "1.21.1",
            Self::V768 => "1.21.3",
            Self::V769 => "1.21.4",
            Self::V770 => "1.21.5",
            Self::V771 => "1.21.6",
            Self::V772 => "1.21.8",
            Self::V773 => "1.21.10",
            Self::V774 => "1.21.11",
        }
    }

    pub fn at_least(self, other: ProtocolVersion) -> bool {
        self >= other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        for v in ProtocolVersion::ALL {
            assert_eq!(ProtocolVersion::from_number(v.number()), Some(v));
        }
        assert_eq!(ProtocolVersion::from_number(764), None);
        assert_eq!(ProtocolVersion::from_number(775), None);
        assert_eq!(ProtocolVersion::LATEST.number(), 774);
    }
}
