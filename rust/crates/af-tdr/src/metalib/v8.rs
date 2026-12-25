//! PH v8 (proto_zn2ds). Inline identifiers, offsets relative to 0xa4.
//! Keep this explicit so the v11 parser never accepts a v8 zone library.
use super::*;

const BASE: usize = 0xa4;
impl Raw<'_> {
    fn inline_name(&self, at: usize) -> Result<String, MetalibError> {
        let b = self.0.get(at..at + 64).ok_or(MetalibError::Bounds(at as u32))?;
        let len = b.iter().position(|c| *c == 0).unwrap_or(64);
        if len == 0 || !b[..len].iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_') {
            return Err(MetalibError::Text(at as u32));
        }
        Ok(String::from_utf8_lossy(&b[..len]).into_owned())
    }
}

impl Metalib {
    pub fn parse_v8(data: &[u8]) -> Result<Self, MetalibError> {
        let raw = Raw(data);
        let h = raw.words::<41>(0).ok_or(MetalibError::NotTdr)?;
        if h[0] != 0x802d6 || h[3] as usize != data.len() || h[9] > 1024 || h[11] > 65536 {
            return Err(MetalibError::NotTdr);
        }
        let mut lib = Self {
            sha256: hex(&Sha256::digest(data)),
            macros: HashMap::new(),
            structs: HashMap::new(),
        };
        for i in 0..h[11] as usize {
            let p = BASE + i * 72;
            lib.macros
                .insert(raw.inline_name(p)?, raw.u32(p + 64).ok_or(MetalibError::NotTdr)? as i32);
        }
        let mut headers = HashMap::new();
        for i in 0..h[9] as usize {
            let [off, len] = raw.words::<2>(BASE + h[21] as usize + i * 8).ok_or(MetalibError::NotTdr)?;
            let p = BASE + off as usize;
            let s = raw.words::<30>(p).ok_or(MetalibError::Bounds(off))?;
            if s[12] != off || s[11] > 1024 || len < 188 + 192 * s[11] || p + len as usize > data.len() {
                return Err(MetalibError::Bounds(off));
            }
            headers.insert(off, (raw.inline_name(p + 120)?, s));
        }
        for (&off, (name, s)) in &headers {
            let mut fields = Vec::new();
            for i in 0..s[11] {
                let p = off as usize + 188 + 192 * i as usize;
                let f = raw.words::<34>(BASE + p).ok_or(MetalibError::Bounds(off))?;
                let refer = if f[8] > 1 && f[23] != NONE {
                    if !(off + 188..off + 188 + 192 * i).contains(&f[23]) || !(f[23] - off - 188).is_multiple_of(192) {
                        return Err(MetalibError::Bounds(f[23]));
                    }
                    Some(raw.inline_name(BASE + f[23] as usize + 136)?)
                } else {
                    None
                };
                fields.push(FieldMeta {
                    name: raw.inline_name(BASE + p + 136)?,
                    type_id: f[2],
                    element_size: f[5],
                    string_capacity: if f[2] == ty::STRING { f[7] } else { 0 },
                    capacity: f[8],
                    offset: f[9],
                    refer,
                    nested: headers.get(&f[29]).map(|(n, _)| n.clone()),
                    selector: None,
                    union_range: None,
                    union_case: (f[0] != NONE).then_some(f[0]),
                    comment: None,
                });
            }
            lib.structs.insert(
                name.clone(),
                StructMeta {
                    name: name.clone(),
                    native_size: s[6],
                    index: s[13],
                    fields,
                },
            );
        }
        Ok(lib)
    }
}
