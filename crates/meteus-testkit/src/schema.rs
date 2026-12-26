//! A second, independent reading of what the server sends to 26.x clients: an interpreter for
//! the ProtoDef packet schemas in `schema/`. It shares no code with `mc-proto`, so a wrong
//! field order or size in an encoder shows up as an unknown value or as leftover bytes.

use mc_proto::ProtocolVersion;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::Path;

type Res<T> = Result<T, String>;

/// The clientbound packets of one protocol.
pub struct Schema {
    types: Map<String, Value>,
    /// State -> its own types (packets included).
    states: HashMap<String, Map<String, Value>>,
    /// (state, packet id) -> type name.
    packets: HashMap<(String, i32), String>,
}

const FILES: [(i32, &str); 4] = [
    (775, include_str!("../schema/26.1.json")),
    (776, include_str!("../schema/26.2.json")),
    (777, include_str!("../schema/26.3.json")),
    (778, include_str!("../schema/26.4.json")),
];

impl Schema {
    /// `None` for clients before 26.1.
    pub fn load(data_dir: &Path, version: ProtocolVersion) -> Option<Schema> {
        let protocol = version.number();
        if protocol < 775 {
            return None;
        }
        let mut merged: HashMap<String, Map<String, Value>> = HashMap::new();
        for (since, text) in FILES {
            if since > protocol {
                continue;
            }
            let file: Map<String, Value> = serde_json::from_str(text).expect("schema file");
            for (section, types) in file {
                let Value::Object(types) = types else {
                    panic!("schema section {section}")
                };
                merged.entry(section).or_default().extend(types);
            }
        }
        let mut types = merged.remove("types").expect("types");
        // The schema lists the particles with options only.
        types["Particle"][1][1]["type"][1]["default"] = json!("void");
        let read = |p: i32, file: &str| -> Value {
            let path = data_dir.join("versions").join(p.to_string()).join(file);
            serde_json::from_str(&std::fs::read_to_string(path).expect("version data")).expect("version data")
        };
        // The schema's own packet ids name the packets of 26.1; later ids go by the game's name.
        let (old, new) = (read(775, "packets.json"), read(protocol, "packets.json"));
        let mut packets = HashMap::new();
        for state in ["login", "configuration", "play"] {
            let own = &merged[state];
            let (ids, names) = (&own["packet"][1][0]["type"][1], &own["packet"][1][1]["type"][1]);
            for (name, entry) in new[state]["clientbound"].as_object().expect("packets") {
                let id = entry["protocol_id"].as_i64().expect("id") as i32;
                let known = old[state]["clientbound"][name]["protocol_id"]
                    .as_i64()
                    .and_then(|id| ids["mappings"][format!("0x{id:02x}")].as_str())
                    .and_then(|name| names["fields"][name].as_str())
                    .map(str::to_owned);
                let fresh = format!("packet_{}", name.trim_start_matches("minecraft:"));
                let ty = match known {
                    Some(known) => known,
                    None if own.contains_key(&fresh) => fresh,
                    None => continue,
                };
                packets.insert((state.to_owned(), id), ty);
            }
        }
        // Registry ids: those of the schema for 26.1, the version's own after it.
        if protocol > 775 {
            let registries = read(protocol, "registries.json");
            let names = |registry: &str, short: bool| -> Value {
                let mut out = Map::new();
                for (name, entry) in registries[registry]["entries"].as_object().expect(registry) {
                    let mut name = name.replace("minecraft:brigadier:", "brigadier:");
                    if short {
                        name = name.trim_start_matches("minecraft:").to_owned();
                    }
                    out.insert(entry["protocol_id"].to_string(), json!(name));
                }
                Value::Object(out)
            };
            types["SlotComponentType"][1]["mappings"] = names("minecraft:data_component_type", true);
            types["Particle"][1][0]["type"][1]["mappings"] = names("minecraft:particle_type", true);
            let play = merged.get_mut("play").expect("play");
            play["packet_entity_update_attributes"][1][1]["type"][1]["type"][1][0]["type"][1]["mappings"] =
                names("minecraft:attribute", true);
            let extra = types["command_node"][1]
                .as_array_mut()
                .and_then(|fields| fields.iter_mut().find(|f| f["name"] == "extraNodeData"))
                .expect("command node");
            extra["type"][1]["fields"]["2"][1][1]["type"][1]["mappings"] =
                names("minecraft:command_argument_type", false);
        }
        Some(Schema {
            types,
            states: merged,
            packets,
        })
    }

    /// Reads a packet body (id and payload) to its last byte: the schema's name and the fields.
    pub fn read(&self, state: &str, body: &[u8]) -> Res<(&str, Value)> {
        let mut input = Input {
            bytes: body.to_vec(),
            at: 0,
        };
        let id = input.varint()? as i32;
        let name = self
            .packets
            .get(&(state.to_owned(), id))
            .ok_or_else(|| format!("{state} packet {id:#x} is not in the schema"))?;
        let value = self
            .value(state, &json!(name), &mut input, &Scope::TOP)
            .map_err(|e| format!("{name}: {e} at byte {} of {}", input.at, input.bytes.len()))?;
        if input.at != input.bytes.len() {
            let left = input.bytes.len() - input.at;
            return Err(format!("{name}: {left} bytes left over after {value}"));
        }
        Ok((name, value))
    }

    fn value(&self, state: &str, ty: &Value, r: &mut Input, scope: &Scope<'_>) -> Res<Value> {
        let (name, args) = match ty {
            Value::String(name) => (name.as_str(), &Value::Null),
            Value::Array(pair) if pair.len() == 2 => (pair[0].as_str().ok_or("type name")?, &pair[1]),
            other => return Err(format!("type {other}")),
        };
        Ok(match name {
            "void" => Value::Null,
            "varint" => json!(r.varint()? as i32),
            "varlong" => json!(r.varlong()?),
            "bool" => match r.u8()? {
                0 => json!(false),
                1 => json!(true),
                b => return Err(format!("boolean {b}")),
            },
            "u8" => json!(r.u8()?),
            "i8" => json!(r.u8()? as i8),
            "u16" => json!(u16::from_be_bytes(r.array()?)),
            "i16" => json!(i16::from_be_bytes(r.array()?)),
            "u32" => json!(u32::from_be_bytes(r.array()?)),
            "i32" => json!(i32::from_be_bytes(r.array()?)),
            "u64" => json!(u64::from_be_bytes(r.array()?)),
            "i64" => json!(i64::from_be_bytes(r.array()?)),
            "f32" => json!(f32::from_be_bytes(r.array()?)),
            "f64" => json!(f64::from_be_bytes(r.array()?)),
            "UUID" => json!(uuid::Uuid::from_bytes(r.array()?).to_string()),
            "lpVec3" => r.low_precision_vector()?,
            "restBuffer" => {
                let rest = r.bytes.len() - r.at;
                json!(r.take(rest)?)
            }
            "anonymousNbt" => r.nbt()?.ok_or("empty NBT")?,
            "anonOptionalNbt" => r.nbt()?.unwrap_or(Value::Null),
            "pstring" => {
                let n = self.count(state, args, r, scope)?;
                json!(std::str::from_utf8(r.take(n)?).map_err(|e| e.to_string())?)
            }
            "buffer" => {
                let n = self.count(state, args, r, scope)?;
                json!(r.take(n)?)
            }
            "option" => match r.u8()? {
                0 => Value::Null,
                1 => self.value(state, args, r, scope)?,
                b => return Err(format!("optional marker {b}")),
            },
            "array" => {
                let n = self.count(state, args, r, scope)?;
                let mut out = Vec::new();
                for i in 0..n {
                    let item = self.value(state, &args["type"], r, scope);
                    out.push(item.map_err(|e| format!("[{i}/{n}] {e}"))?);
                }
                Value::Array(out)
            }
            "container" => {
                let mut out = Map::new();
                for field in args.as_array().ok_or("container")? {
                    let inner = Scope {
                        fields: Some(&out),
                        parent: Some(scope),
                    };
                    let anon = field["anon"] == true;
                    let name = field["name"].as_str().unwrap_or("?");
                    let value = self
                        .value(state, &field["type"], r, &inner)
                        .map_err(|e| format!("{name}: {e}"))?;
                    match value {
                        Value::Object(inner) if anon => out.extend(inner),
                        _ if anon => {}
                        value => {
                            out.insert(name.to_owned(), value);
                        }
                    }
                }
                Value::Object(out)
            }
            "switch" => {
                let key = scope.text(args["compareTo"].as_str().ok_or("compareTo")?)?;
                let ty = args["fields"].get(&key).or_else(|| args.get("default"));
                let ty = ty.ok_or_else(|| format!("no layout for {key}"))?;
                self.value(state, ty, r, scope)?
            }
            "mapper" => {
                let raw = self.value(state, &args["type"], r, scope)?;
                let name = args["mappings"].get(raw.to_string());
                name.ok_or_else(|| format!("unknown value {raw}"))?.clone()
            }
            "bitfield" => r.bitfield(args)?,
            "bitflags" => {
                let raw = self.value(state, &args["type"], r, scope)?;
                let bits = raw.as_i64().ok_or("flags")?;
                let mut out = Map::new();
                for (i, flag) in args["flags"].as_array().ok_or("flags")?.iter().enumerate() {
                    out.insert(flag.as_str().unwrap_or("?").to_owned(), json!(bits >> i & 1 != 0));
                }
                Value::Object(out)
            }
            "registryEntryHolder" => match r.varint()? {
                0 => self.value(state, &args["otherwise"]["type"], r, scope)?,
                n => json!(n - 1),
            },
            "registryEntryHolderSet" => match r.varint()? {
                0 => self.value(state, &args["base"]["type"], r, scope)?,
                n => {
                    let mut out = Vec::new();
                    for _ in 1..n {
                        out.push(self.value(state, &args["otherwise"]["type"], r, scope)?);
                    }
                    Value::Array(out)
                }
            },
            "topBitSetTerminatedArray" => {
                let mut out = Vec::new();
                loop {
                    let first = *r.bytes.get(r.at).ok_or("end of packet")?;
                    r.bytes[r.at] = first & 0x7F;
                    out.push(self.value(state, &args["type"], r, scope)?);
                    if first & 0x80 == 0 {
                        break Value::Array(out);
                    }
                }
            }
            "entityMetadataLoop" => {
                let mut out = Vec::new();
                while *r.bytes.get(r.at).ok_or("end of packet")? != 0xFF {
                    out.push(self.value(state, &args["type"], r, scope)?);
                }
                r.at += 1;
                Value::Array(out)
            }
            // The steps of a move since 26.3: the on-ground bit and their number in one varint.
            "entityPath" | "entityPathImmediate" => {
                let flags = r.varint()?;
                let mut out = json!({ "onGround": flags & 1 != 0 });
                if flags >> 1 != 0 && name == "entityPathImmediate" {
                    out["startImmediately"] = self.value(state, &json!("bool"), r, scope)?;
                }
                let step = json!([
                    "container",
                    [
                        { "name": "ticks", "type": "varint" },
                        { "name": "dX", "type": "i16" },
                        { "name": "dY", "type": "i16" },
                        { "name": "dZ", "type": "i16" }
                    ]
                ]);
                let mut steps = Vec::new();
                for _ in 0..flags >> 1 {
                    steps.push(self.value(state, &step, r, scope)?);
                }
                out["steps"] = Value::Array(steps);
                out
            }
            other => {
                let ty = self.states[state].get(other).or_else(|| self.types.get(other));
                let ty = ty.ok_or_else(|| format!("unknown type {other}"))?;
                self.value(state, ty, r, scope)?
            }
        })
    }

    fn count(&self, state: &str, args: &Value, r: &mut Input, scope: &Scope<'_>) -> Res<usize> {
        let n = match (&args["count"], &args["countType"]) {
            (Value::Number(n), _) => n.as_i64(),
            (Value::String(field), _) => scope.text(field)?.parse().ok(),
            (_, ty) => self.value(state, ty, r, scope)?.as_i64(),
        };
        let n = n.and_then(|n| usize::try_from(n).ok()).ok_or("count")?;
        if n > r.bytes.len() - r.at {
            return Err(format!("{n} elements in {} bytes", r.bytes.len() - r.at));
        }
        Ok(n)
    }
}

/// The fields read so far, for `switch` and counted arrays.
struct Scope<'a> {
    fields: Option<&'a Map<String, Value>>,
    parent: Option<&'a Scope<'a>>,
}

impl Scope<'_> {
    const TOP: Scope<'static> = Scope {
        fields: None,
        parent: None,
    };

    /// The value at a path like `../flags/has_command`, as text.
    fn text(&self, path: &str) -> Res<String> {
        let missing = || format!("no field {path}");
        let (mut scope, mut path_left) = (self, path);
        while let Some(rest) = path_left.strip_prefix("../") {
            (scope, path_left) = (scope.parent.ok_or_else(missing)?, rest);
        }
        let mut parts = path_left.split('/');
        let mut value = scope
            .fields
            .and_then(|f| f.get(parts.next()?))
            .ok_or_else(missing)?;
        for part in parts {
            value = value.get(part).ok_or_else(missing)?;
        }
        Ok(value.as_str().map_or_else(|| value.to_string(), str::to_owned))
    }
}

struct Input {
    bytes: Vec<u8>,
    at: usize,
}

impl Input {
    fn take(&mut self, n: usize) -> Res<&[u8]> {
        let end = self
            .at
            .checked_add(n)
            .filter(|&end| end <= self.bytes.len())
            .ok_or("end of packet")?;
        let out = &self.bytes[self.at..end];
        self.at = end;
        Ok(out)
    }

    fn array<const N: usize>(&mut self) -> Res<[u8; N]> {
        self.take(N)?.try_into().map_err(|_| "end of packet".to_owned())
    }

    fn u8(&mut self) -> Res<u8> {
        Ok(self.take(1)?[0])
    }

    fn varint(&mut self) -> Res<u32> {
        let mut out = 0;
        for shift in (0..35).step_by(7) {
            let b = self.u8()?;
            out |= u32::from(b & 0x7F) << shift;
            if b & 0x80 == 0 {
                return Ok(out);
            }
        }
        Err("varint too long".into())
    }

    fn varlong(&mut self) -> Res<i64> {
        let mut out = 0;
        for shift in (0..70).step_by(7) {
            let b = self.u8()?;
            out |= i64::from(b & 0x7F) << shift;
            if b & 0x80 == 0 {
                return Ok(out);
            }
        }
        Err("varlong too long".into())
    }

    fn bitfield(&mut self, fields: &Value) -> Res<Value> {
        let fields = fields.as_array().ok_or("bitfield")?;
        let size = |f: &Value| f["size"].as_u64().unwrap_or(0) as u32;
        let mut left: u32 = fields.iter().map(size).sum();
        let mut bits = 0u64;
        for &b in self.take(left as usize / 8)? {
            bits = bits << 8 | u64::from(b);
        }
        let mut out = Map::new();
        for f in fields {
            let n = size(f);
            left -= n;
            let raw = (bits >> left & ((1 << n) - 1)) as i64;
            let signed = f["signed"] == true && raw >> (n - 1) & 1 == 1;
            out.insert(
                f["name"].as_str().unwrap_or("?").to_owned(),
                json!(if signed { raw - (1 << n) } else { raw }),
            );
        }
        Ok(Value::Object(out))
    }

    /// 0, or 48 bits: scale (2), more scale follows (1), three axes of 15.
    fn low_precision_vector(&mut self) -> Res<Value> {
        let first = self.u8()?;
        if first == 0 {
            return Ok(json!([0.0, 0.0, 0.0]));
        }
        let second = u64::from(self.u8()?);
        let rest = u64::from(u32::from_be_bytes(self.array()?));
        let bits = rest << 16 | second << 8 | u64::from(first);
        let mut scale = bits & 3;
        if bits & 4 != 0 {
            scale |= u64::from(self.varint()?) << 2;
        }
        let axis = |shift: u32| ((bits >> shift & 0x7FFF) as f64 * 2.0 / 32766.0 - 1.0) * scale as f64;
        Ok(json!([axis(3), axis(18), axis(33)]))
    }

    /// A nameless tag; `None` for the end tag.
    fn nbt(&mut self) -> Res<Option<Value>> {
        match self.u8()? {
            0 => Ok(None),
            ty => self.tag(ty, 0).map(Some),
        }
    }

    fn text(&mut self) -> Res<String> {
        let n = u16::from_be_bytes(self.array()?);
        Ok(String::from_utf8_lossy(self.take(n.into())?).into_owned())
    }

    fn tag(&mut self, ty: u8, depth: u32) -> Res<Value> {
        if depth > 512 {
            return Err("NBT too deep".into());
        }
        Ok(match ty {
            1 => json!(self.u8()? as i8),
            2 => json!(i16::from_be_bytes(self.array()?)),
            3 => json!(i32::from_be_bytes(self.array()?)),
            4 => json!(i64::from_be_bytes(self.array()?)),
            5 => json!(f32::from_be_bytes(self.array()?)),
            6 => json!(f64::from_be_bytes(self.array()?)),
            8 => json!(self.text()?),
            7 | 11 | 12 | 9 => {
                let item = match ty {
                    7 => 1,
                    11 => 3,
                    12 => 4,
                    _ => self.u8()?,
                };
                let n = i32::from_be_bytes(self.array()?);
                if item == 0 && n > 0 {
                    return Err("list of end tags".into());
                }
                let mut out = Vec::new();
                for _ in 0..n {
                    out.push(self.tag(item, depth + 1)?);
                }
                Value::Array(out)
            }
            10 => {
                let mut out = Map::new();
                loop {
                    match self.u8()? {
                        0 => break Value::Object(out),
                        ty => {
                            let name = self.text()?;
                            let value = self.tag(ty, depth + 1)?;
                            out.insert(name, value);
                        }
                    }
                }
            }
            other => return Err(format!("NBT tag {other}")),
        })
    }
}

/// One 16x16x16 section of a chunk packet: counts, block states and biomes as sent.
#[derive(Debug)]
pub struct SchemaSection {
    pub non_air: i16,
    pub fluids: i16,
    pub blocks: Vec<i32>,
    pub biomes: Vec<i32>,
}

/// Reads the section data of a 26.x chunk to its last byte.
pub fn chunk_sections(
    data: &[u8],
    version: ProtocolVersion,
    block_bits: u32,
    biome_bits: u32,
) -> Res<Vec<SchemaSection>> {
    let mut r = Input {
        bytes: data.to_vec(),
        at: 0,
    };
    let mut out = Vec::new();
    while r.at < r.bytes.len() {
        let non_air = i16::from_be_bytes(r.array()?);
        let fluids = i16::from_be_bytes(r.array()?);
        let blocks = container(&mut r, 4096, 4, 8, block_bits)?;
        // Up to 26.3 a biome covers 4x4x4 blocks; since then each block has its own.
        let biomes = if version.number() < 778 {
            container(&mut r, 64, 1, 3, biome_bits)?
        } else {
            container(&mut r, 4096, 1, 8, biome_bits)?
        };
        out.push(SchemaSection {
            non_air,
            fluids,
            blocks,
            biomes,
        });
    }
    Ok(out)
}

fn container(r: &mut Input, n: usize, least: u32, most: u32, global: u32) -> Res<Vec<i32>> {
    let sent = u32::from(r.u8()?);
    if sent == 0 {
        return Ok(vec![r.varint()? as i32; n]);
    }
    let palette = if sent <= most {
        let len = r.varint()? as usize;
        let mut palette = Vec::new();
        for _ in 0..len {
            palette.push(r.varint()? as i32);
        }
        Some(palette)
    } else {
        None
    };
    // The client widens small sizes and uses its registry's size without a palette.
    let bits = if palette.is_some() {
        sent.max(least)
    } else {
        global
    } as usize;
    let per = 64 / bits;
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        let long = u64::from_be_bytes(r.array()?);
        for i in 0..per.min(n - out.len()) {
            let raw = (long >> (i * bits) & ((1 << bits) - 1)) as usize;
            out.push(match &palette {
                Some(palette) => *palette.get(raw).ok_or("palette index")?,
                None => raw as i32,
            });
        }
    }
    Ok(out)
}
