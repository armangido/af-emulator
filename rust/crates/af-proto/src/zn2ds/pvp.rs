use super::*;

pub const MAGIC: u16 = 12867;
pub const MAX_FORWARD: usize = 4096;
pub const SYNC_OK: i32 = 0;
pub const FORWARD_MACROS: &[(&str, i32)] = &[
    ("PROTOCOL_MAGIC", MAGIC as i32),
    ("MAX_DSM_FORWARDING_LEN", MAX_FORWARD as i32),
    ("_ERROR_NO_ERROR", SYNC_OK),
];

pub const PVP: std::ops::RangeInclusive<i32> = 0x1000..=0x1fff;
pub const BOMB: i32 = 0x1001;
pub const TDM: i32 = 0x1002;
pub const PVP_MACROS: &[(&str, i32)] = &[
    ("MATCH_TYPE_PVP_WILDCAST", *PVP.start()),
    ("MATCH_TYPE_PVP_WILDCAST_END", *PVP.end()),
    ("MATCH_TYPE_PVP_BM", BOMB),
    ("MATCH_TYPE_PVP_TDM", TDM),
];

// PH proto_c2zn ZN2CEndMatchStatis.PVPStatis field words 32/31, also
// StatisReport.PVP. Never default an unknown MatchType to a PvP scoreboard.
impl ZN2CPVPStatis {
    fn check(tag: i32) -> Result<()> {
        if !PVP.contains(&tag) {
            return Err(TdrError::Invalid {
                field: "MatchType",
                detail: format!("unsupported scoreboard {tag}"),
            });
        }
        Ok(())
    }
    pub(super) fn encode_selected(&self, tag: i32, w: &mut Writer) -> Result<()> {
        Self::check(tag)?;
        self.encode(w)
    }
    pub(super) fn decode_selected(tag: i32, r: &mut Reader<'_>) -> Result<Self> {
        Self::check(tag)?;
        Self::decode(r)
    }
}

// INFERRED: v8 ZN2DSPkgHead lengths count bytes. Only a DSM adapter with
// a matching peer should opt into this framing. No fragmentation is defined.
pub fn forwarding_bytes(cmd: u16, body: &[u8]) -> Result<Vec<u8>> {
    if body.len() > MAX_FORWARD - ZN2DSPkgHead::SPEC.native_size as usize {
        return Err(TdrError::ArrayTooLong {
            field: "Buff",
            count: body.len(),
            cap: MAX_FORWARD - 8,
        });
    }
    let mut bytes = ZN2DSPkgHead {
        magic: MAGIC,
        cmd,
        head_len: 8,
        body_len: body.len() as u16,
    }
    .to_bytes()?;
    bytes.extend_from_slice(body);
    Ok(bytes)
}

pub fn split_forwarded(bytes: &[u8]) -> Result<(u16, &[u8])> {
    let mut r = Reader::new(bytes);
    let head = ZN2DSPkgHead::decode(&mut r)?;
    if head.magic != MAGIC || head.head_len != 8 || bytes.len() > MAX_FORWARD || usize::from(head.body_len) != r.remaining() {
        return Err(TdrError::Invalid {
            field: "ZN2DSPkgHead",
            detail: "bad magic or length".into(),
        });
    }
    Ok((head.cmd, &bytes[8..]))
}

/// TGame.exe 0x15052fe zeroes 0xcb21 bytes, 0x1505324 writes 1 and
/// 0x1505333 writes 0xcb19. 0x1491260 gets buffer+16 and a separate mode.
/// The last 51985 bytes exactly fit PH StatisReport. This function accepts
/// that pre-send image only. The intervening bytes are NOT DERIVED.
pub fn decode_game_over(mode: i32, bytes: &[u8]) -> Result<PVPStatisReport> {
    ZN2CPVPStatis::check(mode)?;
    if bytes.len() != 0xcb21 || bytes[..4] != [1, 0, 0x19, 0xcb] {
        return Err(TdrError::Invalid {
            field: "SendGameOverReport",
            detail: "wrong buffer size or header".into(),
        });
    }
    let mut w = Writer::new();
    pack(PVPStatisReport::SPEC, &bytes[16..], &mut w)?;
    PVPStatisReport::from_bytes(&w.into_bytes())
}

// PvP statistics contain only scalars and structs. Convert the fixed-capacity
// Win32 image into the count-limited form for the generated decoder. No string
// pointers, variable-width values or unions may be interpreted here.
fn pack(spec: Spec, mut bytes: &[u8], w: &mut Writer) -> Result<()> {
    let bad = || TdrError::Invalid {
        field: spec.name,
        detail: "unsupported native field".into(),
    };
    let mut counts = Vec::new();
    for f in spec.fields {
        let cap = f.capacity as usize;
        let n = if let Some(name) = f.refer {
            let value = counts
                .iter()
                .find_map(|&(key, value)| (key == name).then_some(value))
                .ok_or_else(bad)?;
            count_of(value, f.name, cap)?
        } else {
            cap
        };
        let unit = f.element_size as usize;
        let (array, tail) = bytes.split_at_checked(unit * cap).ok_or_else(bad)?;
        bytes = tail;
        if let Some(nested) = f.nested {
            let child = *SCOREBOARD_SPECS.iter().find(|s| s.name == nested).ok_or_else(bad)?;
            if child.native_size != f.element_size {
                return Err(bad());
            }
            for element in array.chunks_exact(unit).take(n) {
                pack(child, element, w)?;
            }
        } else {
            if !matches!(f.type_id, I8 | U8 | I16 | U16 | I32 | U32 | I64 | U64) {
                return Err(bad());
            }
            for element in array.chunks_exact(unit).take(n) {
                let value = element.iter().rev().fold(0u64, |a, &b| (a << 8) | u64::from(b));
                if cap == 1 {
                    counts.push((f.name, value as i64));
                }
                for &b in element.iter().rev() {
                    w.u8(b);
                }
            }
        }
    }
    Ok(())
}
