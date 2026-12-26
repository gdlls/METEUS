use mc_nbt::{
    Compound, Limits, List, NbtError, Tag, TagType, read_named, read_unnamed, write_named, write_unnamed,
};

fn sample() -> Tag {
    let mut inner = Compound::new();
    inner.insert("Name", "minecraft:oak_stairs");
    let mut props = Compound::new();
    props.insert("facing", "north");
    props.insert("half", "bottom");
    inner.insert("Properties", props);

    let mut palette = List::new();
    palette.push(Tag::Compound(inner));

    let mut root = Compound::new();
    root.insert("palette", palette);
    root.insert(
        "data",
        Tag::LongArray(vec![0, -1, i64::MIN, 0x0123_4567_89AB_CDEF]),
    );
    root.insert("b", 1i8);
    root.insert("s", -2i16);
    root.insert("i", 70000i32);
    root.insert("f", 0.5f32);
    root.insert("d", -1.25f64);
    root.insert("ba", Tag::ByteArray(vec![1, -1, 127]));
    root.insert("ia", Tag::IntArray(vec![1, -1, i32::MAX]));
    root.insert("text", "로비 \u{1F600} a\0b");
    root.insert("empty", List::empty_of(TagType::Compound));
    Tag::Compound(root)
}

#[test]
fn named_round_trip() {
    let t = sample();
    let mut out = Vec::new();
    write_named("root", &t, &mut out);
    let (name, back, used) = read_named(&out, Limits::DISK).unwrap();
    assert_eq!(name, "root");
    assert_eq!(back, t);
    assert_eq!(used, out.len());
    // Re-encoding is byte-identical.
    let mut again = Vec::new();
    write_named("root", &back, &mut again);
    assert_eq!(again, out);
}

#[test]
fn unnamed_round_trip_and_empty() {
    let t = sample();
    let mut out = Vec::new();
    write_unnamed(Some(&t), &mut out);
    let (back, used) = read_unnamed(&out, Limits::NETWORK).unwrap();
    assert_eq!(back.as_ref(), Some(&t));
    assert_eq!(used, out.len());

    let mut empty = Vec::new();
    write_unnamed(None, &mut empty);
    assert_eq!(empty, [0]);
    assert_eq!(read_unnamed(&empty, Limits::NETWORK).unwrap(), (None, 1));
}

#[test]
fn empty_list_keeps_element_type() {
    let mut out = Vec::new();
    write_unnamed(Some(&Tag::List(List::empty_of(TagType::Compound))), &mut out);
    assert_eq!(out, [9, 10, 0, 0, 0, 0]);
}

#[test]
fn truncated_input_errors() {
    let mut out = Vec::new();
    write_named("", &sample(), &mut out);
    for cut in [1, 2, 5, out.len() / 2, out.len() - 1] {
        assert!(read_named(&out[..cut], Limits::DISK).is_err(), "cut at {cut}");
    }
}

#[test]
fn depth_limit() {
    // 600 nested lists of lists.
    let mut bytes = vec![9u8]; // root list
    for _ in 0..600 {
        bytes.extend_from_slice(&[9, 0, 0, 0, 1]); // elem type list, length 1
    }
    bytes.extend_from_slice(&[0, 0, 0, 0, 0]);
    let err = read_unnamed(&bytes, Limits::NETWORK).unwrap_err();
    assert_eq!(err, NbtError::TooDeep);
}

#[test]
fn size_limit() {
    let t = Tag::ByteArray(vec![0; 4096]);
    let mut out = Vec::new();
    write_unnamed(Some(&t), &mut out);
    let small = Limits {
        max_bytes: 1024,
        max_depth: 512,
    };
    assert!(read_unnamed(&out, small).is_err());
}

#[test]
fn huge_declared_length_does_not_allocate() {
    // A long array claiming 2^31-1 elements in a 10-byte buffer.
    let bytes = [12u8, 0x7F, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0, 0];
    assert_eq!(
        read_unnamed(&bytes, Limits::NETWORK).unwrap_err(),
        NbtError::UnexpectedEnd
    );
}

#[test]
fn snbt_display() {
    let mut c = Compound::new();
    c.insert("a", 1i8);
    c.insert("b c", "x\"y");
    c.insert("l", Tag::LongArray(vec![1, 2]));
    assert_eq!(Tag::Compound(c).to_string(), r#"{a:1b,"b c":"x\"y",l:[L;1L,2L]}"#);
}

#[test]
fn rejects_non_empty_list_of_end_and_handles_large_compound_duplicates() {
    let bad = [9u8, 0, 0, 0, 0, 3];
    assert_eq!(
        read_unnamed(&bad, Limits::NETWORK).unwrap_err(),
        NbtError::BadTagType(0)
    );

    let mut raw = vec![10u8]; // Compound
    for i in 0..100i32 {
        let key = format!("k{i}");
        raw.push(3); // Int
        raw.extend_from_slice(&(key.len() as u16).to_be_bytes());
        raw.extend_from_slice(key.as_bytes());
        raw.extend_from_slice(&i.to_be_bytes());
    }
    // Duplicate key k5 with new value 999
    raw.push(3);
    raw.extend_from_slice(&2u16.to_be_bytes());
    raw.extend_from_slice(b"k5");
    raw.extend_from_slice(&999i32.to_be_bytes());
    raw.push(0); // End

    let (tag, _) = read_unnamed(&raw, Limits::NETWORK).unwrap();
    let t = tag.unwrap();
    let c = t.as_compound().unwrap();
    assert_eq!(c.len(), 100);
    assert_eq!(c.get_i32("k5"), Some(999));
}
