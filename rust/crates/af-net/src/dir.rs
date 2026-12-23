//! DIR (port 9010): the TCLS server list.
//!
//! `CldMsgHead` = `TPDUBase` (12, `BodyLen` at +4) + `DirMsgHead` (`MsgID` +12, `Seq` +16,
//! `ErrorCode` +20, ISP +24, province +25). The reply copies the request header, sets
//! `MsgID = 0x1772` (GetDirTree_Rsp) and appends `GetDirTreeRsp { NodeCount, PackFlag,
//! PackNodes, DataLen, NodeData }` holding a root, one category and one leaf (`TreeNodeEntry`).
//! Struct layouts come from the DIR metalib in TCLS `DirInfo3_0.dll`; the values (leaf ID
//! 0x01010101, flag 3, `host:port;` connect URL) are the ones the Python server proved.

pub const REQUEST_LEN: usize = 26;
pub const MSG_GET_DIR_TREE_RSP: u32 = 0x1772;
pub const LEAF_ID: u32 = 0x0101_0101;
pub const CATEGORY_ID: u32 = 0x0101_0100;

fn string(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&((s.len() + 1) as u32).to_be_bytes());
    out.extend_from_slice(s.as_bytes());
    out.push(0);
}

fn category(out: &mut Vec<u8>, id: u32, parent: u32, name: &str, flag: u32) {
    out.extend_from_slice(&0u16.to_be_bytes()); // NodeType = category
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(&parent.to_be_bytes());
    out.extend_from_slice(&flag.to_be_bytes());
    string(out, name);
    out.extend_from_slice(&0i32.to_be_bytes()); // CltAttr
    out.extend_from_slice(&0i32.to_be_bytes()); // CltAttr1
    string(out, ""); // AppStaticAttr.Buf
    out.push(1); // Status
    out.extend_from_slice(&0u16.to_be_bytes()); // AppDynamicAttr.BufLen
}

pub struct DirConfig<'a> {
    pub server_name: &'a str,
    pub host: &'a str,
    pub role_port: u16,
    pub game_version: &'a str,
}

fn leaf(out: &mut Vec<u8>, c: &DirConfig<'_>) {
    out.extend_from_slice(&1u16.to_be_bytes()); // NodeType = leaf
    out.extend_from_slice(&LEAF_ID.to_be_bytes());
    out.extend_from_slice(&CATEGORY_ID.to_be_bytes());
    out.extend_from_slice(&3u32.to_be_bytes()); // Flag
    string(out, c.server_name);
    out.extend_from_slice(&0u32.to_be_bytes()); // BitmapMask
    string(out, &format!("tcp://{}:{}", c.host, c.role_port)); // VirConnUrl
    string(out, c.game_version); // CurVersion
    out.extend_from_slice(&3i32.to_be_bytes()); // CltAttr
    out.extend_from_slice(&0i32.to_be_bytes()); // CltAttr1
    string(out, "");
    out.push(1); // Status
    // Dir.dll splits ConnectUrl as "host:port;" — a "tcp://" prefix breaks the port parse.
    string(out, &format!("{}:{};", c.host, c.role_port));
    out.extend_from_slice(&0u16.to_be_bytes());
}

pub fn response(request: &[u8], c: &DirConfig<'_>) -> Option<Vec<u8>> {
    if request.len() != REQUEST_LEN {
        return None;
    }
    let mut nodes = Vec::new();
    category(&mut nodes, 0, 0, "Root", 0);
    category(&mut nodes, CATEGORY_ID, 0, c.server_name, 3);
    leaf(&mut nodes, c);
    let mut body = Vec::new();
    body.extend_from_slice(&3u16.to_be_bytes()); // NodeCount
    body.push(0x81); // PackFlag: first and last pack
    body.extend_from_slice(&3u16.to_be_bytes()); // PackNodes
    body.extend_from_slice(&(nodes.len() as u16).to_be_bytes());
    body.extend_from_slice(&nodes);
    let mut out = request.to_vec();
    out[4..8].copy_from_slice(&(body.len() as u32).to_be_bytes());
    out[12..16].copy_from_slice(&MSG_GET_DIR_TREE_RSP.to_be_bytes());
    out[20..24].copy_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&body);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dir_tree_matches_python_bytes() {
        let req = [0x11u8; 26];
        let c = DirConfig { server_name: "Assault Fire Local", host: "127.0.0.1", role_port: 65005, game_version: "1.0.0.24" };
        let r = response(&req, &c).unwrap();
        assert_eq!(&r[12..16], &[0, 0, 0x17, 0x72]);
        assert_eq!(&r[20..24], &[0, 0, 0, 0]);
        assert_eq!(r[24], 0x11);
        let body = &r[26..];
        assert_eq!(u32::from_be_bytes(r[4..8].try_into().unwrap()) as usize, body.len());
        assert_eq!(&body[..5], &[0, 3, 0x81, 0, 3]);
        let text = String::from_utf8_lossy(body);
        assert!(text.contains("127.0.0.1:65005;\0"));
        assert!(text.contains("tcp://127.0.0.1:65005\0"));
        assert!(response(&req[..25], &c).is_none());
    }
}
