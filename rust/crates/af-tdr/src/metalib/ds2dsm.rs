//! PH proto_ds2dsm has v8 inline names and a directory of (offset, size)
//! pairs relative to 0xa4. Its wire-minimum offsets are field word 9.
use super::*;

const BASE: usize = 0xa4;
const HEADER: usize = 0xbc;
const FIELD: usize = 0xc0;

impl Metalib {
    pub fn parse_ds2dsm(data: &[u8]) -> Result<Self, MetalibError> {
        let raw = Raw(data);
        let word = |p: usize| raw.u32(p).ok_or(MetalibError::Bounds(p as u32));
        let name = |p: usize, len| {
            let bytes = data.get(p..p + len).ok_or(MetalibError::Bounds(p as u32))?;
            let s = bytes.split(|b| *b == 0).next().unwrap_or_default();
            if s.is_empty() || !s.is_ascii() {
                return Err(MetalibError::Text(p as u32));
            }
            Ok(String::from_utf8_lossy(s).into_owned())
        };
        if word(0)? != 0x802d6
            || name(0x84, 32)? != "proto_ds2dsm"
            || word(12)? as usize != data.len()
        {
            return Err(MetalibError::NotTdr);
        }
        let mut macros = HashMap::new();
        for i in 0..word(0x2c)? as usize {
            let p = BASE + i * 72;
            macros.insert(name(p, 64)?, word(p + 64)? as i32);
        }
        let mut structs = HashMap::new();
        let dir = BASE + word(0x54)? as usize;
        for i in 0..word(0x24)? as usize {
            let at = dir + 8 * i;
            let offset = word(at)?;
            let p = BASE + offset as usize;
            let size = word(at + 4)? as usize;
            let count = word(p + 44)? as usize;
            if word(p + 48)? != offset || p + size > data.len() || HEADER + FIELD * count > size {
                return Err(MetalibError::Bounds(offset));
            }
            let owner = name(p + 120, 32)?;
            let mut fields = Vec::new();
            for j in 0..count {
                let start = p + HEADER + FIELD * j;
                let f = raw.words::<34>(start).ok_or(MetalibError::Bounds(offset))?;
                let field_name = |ptr: u32| name(BASE + ptr as usize + 136, 32);
                fields.push(FieldMeta {
                    name: name(start + 136, 32)?,
                    type_id: f[2],
                    element_size: f[6],
                    capacity: f[8],
                    offset: f[9],
                    string_capacity: if f[2] == ty::STRING { f[7] } else { 0 },
                    refer: (f[8] > 1 && f[23] != NONE)
                        .then(|| field_name(f[23]))
                        .transpose()?,
                    nested: matches!(f[2], ty::STRUCT | ty::UNION)
                        .then(|| name(BASE + f[29] as usize + 120, 32))
                        .transpose()?,
                    selector: (f[2] == ty::UNION).then(|| field_name(f[26])).transpose()?,
                    union_case: (f[0] != NONE).then_some(f[0]),
                    union_range: None,
                    comment: None,
                });
            }
            structs.insert(
                owner.clone(),
                StructMeta {
                    name: owner,
                    native_size: word(p + 24)?,
                    index: word(p + 52)?,
                    fields,
                },
            );
        }
        Ok(Self {
            sha256: hex(&Sha256::digest(data)),
            structs,
            macros,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v8_reads_inline_names_and_rejects_bad_directory_extents() {
        let dir = BASE + 72;
        let owner = dir + 8;
        let size = HEADER + FIELD;
        let len = owner + size;
        let mut data = vec![0; len];
        for (p, value) in [
            (0, 0x802d6),
            (12, len),
            (0x24, 1),
            (0x2c, 1),
            (0x54, dir - BASE),
            (BASE + 64, 2),
            (dir, owner - BASE),
            (dir + 4, size),
            (owner + 48, owner - BASE),
            (owner + 44, 1),
            (owner + HEADER + 8, ty::U16 as usize),
        ] {
            data[p..p + 4].copy_from_slice(&(value as u32).to_le_bytes());
        }
        for (p, s) in [
            (0x84, "proto_ds2dsm"),
            (BASE, "ID_DS2DSM_HEART_BEAT"),
            (owner + 120, "Header"),
            (owner + HEADER + 136, "Cmd"),
        ] {
            data[p..p + s.len()].copy_from_slice(s.as_bytes());
        }
        let lib = Metalib::parse_ds2dsm(&data).unwrap();
        assert_eq!(lib.macro_value("ID_DS2DSM_HEART_BEAT"), Some(2));
        assert_eq!(lib.struct_meta("Header").unwrap().fields[0].name, "Cmd");
        for n in [0, 1, BASE, len - 1] {
            assert!(Metalib::parse_ds2dsm(&data[..n]).is_err());
        }
        data[dir + 4..dir + 8].fill(0xff);
        assert!(Metalib::parse_ds2dsm(&data).is_err());
    }
}
