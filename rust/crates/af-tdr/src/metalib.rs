//! Read-only reader for the compiled PH `TGame/TDR/proto_c2zn.tdr` metalib (TDR v11, 32-bit).
//!
//! Layout recovered on the owner's Linux server from the shipped file
//! (SHA-256 [`PH_PROTO_C2ZN_SHA256`]) and cross-checked against `server/clan_schema.json`:
//!
//! * every pointer is relative to file offset [`POINTER_BASE`] (`0x114`);
//! * the macro table starts at the pointer base: 16-byte records `(name_ptr, i32 value, _, _)`;
//! * a struct is a 0xB8-byte header (46 x u32) followed by one 0xB4-byte record (45 x u32) per
//!   field. Header word 15 points back at the header itself, word 11 is the field count,
//!   word 6 the native size, word 16 the type index and word 33 the name pointer;
//! * field words: 2 type id, 3 name, 6 element size, 8 string capacity, 9 array capacity,
//!   10 offset, 24 refer-count field record, 30 nested struct header.
//!
//! The reader never trusts a pointer without bounds checks and never executes anything.

mod ds2dsm;

mod v8;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;

/// SHA-256 of the PH 1.0.0.2x `proto_c2zn.tdr` that the layouts in `af-proto` were taken from.
pub const PH_PROTO_C2ZN_SHA256: &str = "712d4eebfeeafe5c977530a59c7ce05d81cf203e2fb0cab1029653dca65758d2";

pub const POINTER_BASE: usize = 0x114;
const STRUCT_HEADER: usize = 0xB8;
const FIELD_RECORD: usize = 0xB4;
const NONE: u32 = 0xFFFF_FFFF;

/// TDR primitive type identifiers as stored in field word 2.
pub mod ty {
    pub const UNION: u32 = 0;
    pub const STRUCT: u32 = 1;
    pub const I8: u32 = 2;
    pub const U8: u32 = 3;
    pub const I16: u32 = 5;
    pub const U16: u32 = 6;
    pub const I32: u32 = 7;
    pub const U32: u32 = 8;
    pub const I64: u32 = 11;
    pub const U64: u32 = 12;
    pub const DATETIME: u32 = 15;
    pub const FLOAT: u32 = 17;
    pub const IP: u32 = 19;
    pub const STRING: u32 = 21;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldMeta {
    pub name: String,
    pub type_id: u32,
    pub element_size: u32,
    pub string_capacity: u32,
    pub capacity: u32,
    pub offset: u32,
    pub refer: Option<String>,
    pub nested: Option<String>,
    /// Sibling field selecting a union arm (ChatPkg.ChatInfo record word 27).
    pub selector: Option<String>,
    /// Selector value of a union arm (ChatInfo arm record word 0).
    pub union_case: Option<u32>,
    /// Inclusive selector interval for ranged v11 arms (words 32, 31).
    pub union_range: Option<(u32, u32)>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructMeta {
    pub name: String,
    pub native_size: u32,
    pub index: u32,
    pub fields: Vec<FieldMeta>,
}

#[derive(Debug)]
pub struct Metalib {
    pub sha256: String,
    pub structs: HashMap<String, StructMeta>,
    pub macros: HashMap<String, i32>,
}

#[derive(Debug, thiserror::Error)]
pub enum MetalibError {
    #[error("cannot read metalib: {0}")]
    Io(#[from] std::io::Error),
    #[error("metalib is not a supported TDR file")]
    NotTdr,
    #[error("metalib pointer {0:#x} out of bounds")]
    Bounds(u32),
    #[error("metalib text at {0:#x} is not valid")]
    Text(u32),
}

struct Raw<'a>(&'a [u8]);

impl Raw<'_> {
    fn u32(&self, off: usize) -> Option<u32> {
        let b = self.0.get(off..off + 4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn words<const N: usize>(&self, off: usize) -> Option<[u32; N]> {
        let mut out = [0u32; N];
        for (i, w) in out.iter_mut().enumerate() {
            *w = self.u32(off + i * 4)?;
        }
        Some(out)
    }
    /// NUL-terminated GBK text; non-ASCII bytes are kept as U+FFFD (comments are Chinese).
    fn text(&self, ptr: u32) -> Option<String> {
        if ptr == NONE || ptr == 0 {
            return None;
        }
        let start = POINTER_BASE.checked_add(ptr as usize)?;
        let tail = self.0.get(start..)?;
        let end = tail.iter().position(|&b| b == 0)?;
        let bytes = &tail[..end];
        Some(bytes.iter().map(|&b| if b.is_ascii() { b as char } else { '\u{FFFD}' }).collect())
    }
    fn ident(&self, ptr: u32) -> Option<String> {
        let t = self.text(ptr)?;
        let ok = !t.is_empty()
            && t.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        ok.then_some(t)
    }
}

impl Metalib {
    pub fn open(path: &Path) -> Result<Self, MetalibError> {
        Self::parse(&std::fs::read(path)?)
    }

    pub fn parse(data: &[u8]) -> Result<Self, MetalibError> {
        if data.len() < POINTER_BASE + STRUCT_HEADER || data[0..4] != [0xD6, 0x02, 0x0B, 0x00] {
            return Err(MetalibError::NotTdr);
        }
        let sha256 = hex(&Sha256::digest(data));
        let raw = Raw(data);

        let mut macros = HashMap::new();
        for i in 0.. {
            let off = POINTER_BASE + i * 16;
            let (Some(np), Some(v)) = (raw.u32(off), raw.u32(off + 4)) else { break };
            match raw.ident(np) {
                Some(name) => {
                    macros.insert(name, v as i32);
                }
                None => break,
            }
        }

        // Pass 1: locate every struct header by its self pointer.
        let mut headers: HashMap<u32, (String, [u32; 46])> = HashMap::new();
        let limit = data.len().saturating_sub(POINTER_BASE + STRUCT_HEADER);
        let mut rel = 0usize;
        while rel < limit {
            if raw.u32(POINTER_BASE + rel + 60) == Some(rel as u32)
                && let Some(h) = raw.words::<46>(POINTER_BASE + rel)
                && (1..1024).contains(&h[11])
                && let Some(name) = raw.ident(h[33])
            {
                headers.insert(rel as u32, (name, h));
            }
            rel += 4;
        }

        // Pass 2: decode fields.
        let mut structs = HashMap::new();
        for (&rel, (name, h)) in &headers {
            let count = h[11] as usize;
            let mut records: Vec<(u32, [u32; 45])> = Vec::with_capacity(count);
            for i in 0..count {
                let at = rel as usize + STRUCT_HEADER + i * FIELD_RECORD;
                let f = raw.words::<45>(POINTER_BASE + at).ok_or(MetalibError::Bounds(at as u32))?;
                records.push((at as u32, f));
            }
            let names: HashMap<u32, String> =
                records.iter().filter_map(|(at, f)| raw.ident(f[3]).map(|n| (*at, n))).collect();
            let mut fields = Vec::with_capacity(count);
            for (at, f) in &records {
                let fname = names.get(at).cloned().ok_or(MetalibError::Text(f[3]))?;
                let refer = (f[9] > 1 && f[24] != NONE).then(|| names.get(&f[24]).cloned()).flatten();
                let nested = matches!(f[2], ty::STRUCT | ty::UNION).then(|| headers.get(&f[30]).map(|(n, _)| n.clone())).flatten();
                let selector = (f[2] == ty::UNION).then(|| names.get(&f[27]).cloned()).flatten();
                fields.push(FieldMeta {
                    name: fname,
                    type_id: f[2],
                    element_size: f[6],
                    string_capacity: if f[2] == ty::STRING { f[8] } else { 0 },
                    capacity: f[9],
                    offset: f[10],
                    refer,
                    nested,
                    selector,
                    union_case: (f[0] != NONE).then_some(f[0]),
                    union_range: (f[0] == NONE && f[32] < f[31] && f[31] != NONE).then_some((f[32], f[31])),
                    comment: raw.text(f[36]),
                });
            }
            structs.insert(name.clone(), StructMeta { name: name.clone(), native_size: h[6], index: h[16], fields });
        }
        Ok(Self { sha256, structs, macros })
    }

    pub fn struct_meta(&self, name: &str) -> Option<&StructMeta> {
        self.structs.get(name)
    }

    pub fn macro_value(&self, name: &str) -> Option<i32> {
        self.macros.get(name).copied()
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Test-only helper that builds a tiny synthetic metalib with the real record geometry.
#[doc(hidden)]
pub mod synth {
    use super::*;

    pub struct FieldSpec<'a> {
        pub name: &'a str,
        pub type_id: u32,
        pub element_size: u32,
        pub capacity: u32,
        pub string_capacity: u32,
        pub refer: Option<&'a str>,
        pub nested: Option<&'a str>,
    }

    pub struct StructSpec<'a> {
        pub name: &'a str,
        pub fields: Vec<FieldSpec<'a>>,
    }

    /// Serialise macros + structs into the PH v11 layout. Strings are placed after all records.
    pub fn build(macros: &[(&str, i32)], structs: &[StructSpec<'_>]) -> Vec<u8> {
        let mut strings: Vec<u8> = Vec::new();
        let string_ptr = |s: &str, pool_base: usize, strings: &mut Vec<u8>| -> u32 {
            let p = pool_base + strings.len();
            strings.extend_from_slice(s.as_bytes());
            strings.push(0);
            p as u32
        };
        let macro_bytes = (macros.len() + 1) * 16;
        let struct_base = macro_bytes.next_multiple_of(4);
        let mut layout = Vec::new();
        let mut cursor = struct_base;
        for s in structs {
            layout.push(cursor);
            cursor += STRUCT_HEADER + s.fields.len() * FIELD_RECORD;
        }
        let pool_base = cursor;
        let mut body = vec![0u8; pool_base];
        let put = |body: &mut [u8], off: usize, v: u32| body[off..off + 4].copy_from_slice(&v.to_le_bytes());
        for (i, (name, v)) in macros.iter().enumerate() {
            let p = string_ptr(name, pool_base, &mut strings);
            put(&mut body, i * 16, p);
            put(&mut body, i * 16 + 4, *v as u32);
        }
        // terminator record: name pointer to an empty string
        let empty = string_ptr("", pool_base, &mut strings);
        put(&mut body, macros.len() * 16, empty);
        let index_of = |n: &str| structs.iter().position(|s| s.name == n).map(|i| layout[i] as u32);
        // Native sizes count a nested struct by its own native size (strings as one byte),
        // while a field's element size is the nested host size; offsets follow native sizes.
        fn native(structs: &[StructSpec<'_>], i: usize, depth: usize) -> u32 {
            assert!(depth < 32, "recursive struct nesting");
            structs[i]
                .fields
                .iter()
                .map(|f| {
                    let unit = f
                        .nested
                        .and_then(|n| structs.iter().position(|s| s.name == n))
                        .map_or(f.element_size, |j| native(structs, j, depth + 1));
                    unit * f.capacity
                })
                .sum()
        }
        for (si, s) in structs.iter().enumerate() {
            let base = layout[si];
            for w in 0..46 {
                put(&mut body, base + w * 4, NONE);
            }
            let mut offset = 0u32;
            let field_at = |k: usize| (base + STRUCT_HEADER + k * FIELD_RECORD) as u32;
            for (k, f) in s.fields.iter().enumerate() {
                let at = field_at(k) as usize;
                for w in 0..45 {
                    put(&mut body, at + w * 4, NONE);
                }
                let np = string_ptr(f.name, pool_base, &mut strings);
                put(&mut body, at + 2 * 4, f.type_id);
                put(&mut body, at + 3 * 4, np);
                put(&mut body, at + 6 * 4, f.element_size);
                put(&mut body, at + 8 * 4, f.string_capacity);
                put(&mut body, at + 9 * 4, f.capacity);
                put(&mut body, at + 10 * 4, offset);
                if let Some(r) = f.refer {
                    let k2 = s.fields.iter().position(|x| x.name == r).unwrap();
                    put(&mut body, at + 24 * 4, field_at(k2));
                }
                if let Some(n) = f.nested {
                    put(&mut body, at + 30 * 4, index_of(n).unwrap());
                }
                let unit = f.nested.and_then(|n| structs.iter().position(|x| x.name == n)).map_or(f.element_size, |j| native(structs, j, 0));
                offset += unit * f.capacity;
            }
            let np = string_ptr(s.name, pool_base, &mut strings);
            debug_assert_eq!(offset, native(structs, si, 0));
            put(&mut body, base + 6 * 4, offset);
            put(&mut body, base + 11 * 4, s.fields.len() as u32);
            put(&mut body, base + 15 * 4, base as u32);
            put(&mut body, base + 16 * 4, si as u32);
            put(&mut body, base + 33 * 4, np);
        }
        let mut out = vec![0u8; POINTER_BASE];
        out[0..4].copy_from_slice(&[0xD6, 0x02, 0x0B, 0x00]);
        out.extend(body);
        out.extend(strings);
        out.extend(vec![0u8; STRUCT_HEADER]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::synth::*;
    use super::*;

    #[test]
    fn parses_synthetic_metalib() {
        let data = build(
            &[("ID_TEST", 0xA008), ("ZONE_ERR_SUCC", 0x8100)],
            &[
                StructSpec {
                    name: "Inner",
                    fields: vec![FieldSpec { name: "Gid", type_id: ty::U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None }],
                },
                StructSpec {
                    name: "Outer",
                    fields: vec![
                        FieldSpec { name: "Count", type_id: ty::U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
                        FieldSpec { name: "Items", type_id: ty::STRUCT, element_size: 8, capacity: 5, string_capacity: 0, refer: Some("Count"), nested: Some("Inner") },
                        FieldSpec { name: "Name", type_id: ty::STRING, element_size: 1, capacity: 1, string_capacity: 32, refer: None, nested: None },
                    ],
                },
            ],
        );
        let lib = Metalib::parse(&data).unwrap();
        assert_eq!(lib.macro_value("ID_TEST"), Some(0xA008));
        let outer = lib.struct_meta("Outer").unwrap();
        assert_eq!(outer.fields.len(), 3);
        assert_eq!(outer.fields[1].refer.as_deref(), Some("Count"));
        assert_eq!(outer.fields[1].nested.as_deref(), Some("Inner"));
        assert_eq!(outer.fields[1].offset, 2);
        assert_eq!(outer.fields[2].string_capacity, 32);
        assert_eq!(outer.native_size, 43);
    }

    #[test]
    fn rejects_non_tdr() {
        assert!(matches!(Metalib::parse(&[0u8; 1024]), Err(MetalibError::NotTdr)));
    }
}
