//! `EntityDataSerializers` ids that differ between the supported protocols. Everything up to
//! 18 (byte 0, int 1, float 3, component 5, optional component 6, item 7, boolean 8, ...) is
//! the same in all of them.

use crate::version::ProtocolVersion;

/// `OPTIONAL_UNSIGNED_INT`.
pub fn optional_unsigned_int(v: ProtocolVersion) -> i32 {
    pose(v) - 1
}

/// `POSE`. The compound tag serializer before it went away in 1.21.9.
pub fn pose(v: ProtocolVersion) -> i32 {
    if v == ProtocolVersion::V765 || v >= ProtocolVersion::V773 {
        20
    } else {
        21
    }
}

/// `VECTOR3`. 26.1 added the sound variants of cats, cows, pigs and chickens before it.
pub fn vector3(v: ProtocolVersion) -> i32 {
    if v >= ProtocolVersion::V775 {
        39
    } else if v >= ProtocolVersion::V774 {
        35
    } else if v >= ProtocolVersion::V773 {
        34
    } else if v >= ProtocolVersion::V770 {
        33
    } else if v >= ProtocolVersion::V766 {
        29
    } else {
        26
    }
}

/// `DYE_COLOR` (cushions, 26.3+).
pub const DYE_COLOR: i32 = 43;

/// `RESOLVABLE_PROFILE` (mannequins, 1.21.9+).
pub fn resolvable_profile(v: ProtocolVersion) -> i32 {
    if v >= ProtocolVersion::V775 {
        41
    } else if v >= ProtocolVersion::V774 {
        37
    } else {
        36
    }
}
