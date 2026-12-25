#!/bin/sh
# Run from rust/ with the PH TGame/TDR directory as the argument.
set -eu
out=crates/af-proto/src/zn2ds.rs
tmp=$(mktemp)
trap 'rm -f "$tmp"' EXIT
python3 tools/gen_tdr_structs.py "$1/proto_zn2ds.tdr" "$tmp" ZN2DS \
    --message GameReportNotify=ID_DS2ZN_NOTIFY_GAMEREPORT \
    --message SyncPlayerInfoReq=ID_ZN2DS_REQ_SYNC_PLAYER_INFO \
    --message SyncPlayerInfoRes=ID_DS2ZN_RES_SYNC_PLAYER_INFO \
    ZN2DSPkgHead GameReportNotify SyncPlayerInfoReq SyncPlayerInfoRes
cat > "$out" <<'HEADER'
//! PH zone/DS v8 bodies and the separate v11 statistics and scoreboard.
//! Regenerate with sh tools/gen_zn2ds.sh /path/to/TGame/TDR.
//! FLOAT coefficients are raw IEEE-754 bits. Only the regular PvP arm is enabled.
#![allow(non_camel_case_types, clippy::all)]

use crate::{FieldSpec, Message, Spec, TdrStruct, count_of};
use af_tdr::metalib::ty::*;
use af_tdr::{Reader, Result, TdrError, Writer};

mod pvp;
pub use pvp::*;

HEADER
cat "$tmp" >> "$out"
python3 tools/gen_tdr_structs.py "$1/proto_c2zn.tdr" "$tmp" SCOREBOARD \
    --extern ZN2CEndMatchStatis=ZN2CPVPStatis PVPStatisReport ZN2CPVPStatis ZN2C_NtfEndMatch
cat "$tmp" >> "$out"
