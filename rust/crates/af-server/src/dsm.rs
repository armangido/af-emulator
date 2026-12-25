//! PH DefaultTGNet.ini selects DSDSMPkg, port 9002 and a 3 s heartbeat.
//! TGOnlineDS.Init requires both DSM and DSA. TGGame.SetServerState calls
//! SendHeartbeat on transitions and resets UniqueId on entry to Ready.
//! Win32 0x949e70 dispatches +0x14c to 0x14b96b0 (ret) on UTGOnlineDS.
//! NOT DERIVED: real transport, crypto, handshake, DS registration, leases,
//! command acceptance or timings. Only explicitly enabled synthetic TCP on
//! loopback, with bare TDR packets, caller-supplied routes and test timeout.
//! INFERRED: register on heartbeat, reserve one Ready DS per match, wait
//! for a matching no-error response. Never reuse an ambiguous assignment.

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpStream};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use af_proto::ds2dsm::*;
use af_proto::room::{GameServerInfo, MatchSettings};
use af_proto::{Message, TdrStruct, wire_ip};

#[cfg(test)]
pub(crate) mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ds {
    connection: u64,
    pub unique_id: i32,
}

/// DSMForwadingPacket, spelling as shipped. LeaseID, GameRoomKey and DSID
/// must come from the caller. They aren't present in DSDSMHeartBeat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Route {
    pub ds: Ds,
    pub lease_id: i32,
    pub game_room_key: u64,
    pub dsid: i32,
}

#[derive(Debug, Clone, Copy)]
pub enum Control {
    RestartGame,
    Exit,
    CheckRestartGame,
}

type Callback = Arc<dyn Fn(Route, &[u8]) + Send + Sync>;

#[derive(Clone, Default)]
pub struct Dsm(Arc<Mutex<Registry>>);

#[derive(Default)]
struct Registry {
    next: u64,
    peers: BTreeMap<u64, Peer>,
    callback: Option<Callback>,
}

struct Peer {
    info: DSInfo,
    socket: Arc<Mutex<TcpStream>>,
    status: Status,
}

enum Status {
    Idle,
    Pending(mpsc::SyncSender<i32>),
    // F107 allocations have a separate ID space and no room late joins.
    Assigned(Option<u64>),
    Unavailable,
}

fn invalid(e: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e.to_string())
}

// DSDSMPkg.Head (Magic, Cmd, HeadLen, BodyLen), Body selected by Head.Cmd.
// INFERRED: use the generated TDR codec directly for the synthetic stream.
fn read_packet(r: &mut impl Read) -> io::Result<(u16, Vec<u8>)> {
    let mut raw = [0; DSDSMPkgHead::SPEC.native_size as usize];
    r.read_exact(&mut raw)?;
    let head = DSDSMPkgHead::from_bytes(&raw).map_err(invalid)?;
    let len = usize::from(head.body_len);
    // DefaultTGNet.ini [UTGame.TGDsDsmNetHandler] MaxPacketLength.
    if head.magic != PROTOCOL_MAGIC as u16
        || usize::from(head.head_len) != raw.len()
        || raw.len() + len > 10240
    {
        return Err(invalid("invalid DSDSMPkg header"));
    }
    let mut body = vec![0; len];
    r.read_exact(&mut body)?;
    Ok((head.cmd, body))
}

fn packet<M: Message>(m: &M) -> io::Result<Vec<u8>> {
    let body = m.to_bytes().map_err(invalid)?;
    let mut bytes = DSDSMPkgHead {
        magic: PROTOCOL_MAGIC as u16,
        cmd: M::CMD,
        head_len: DSDSMPkgHead::SPEC.native_size as u16,
        body_len: u16::try_from(body.len()).map_err(invalid)?,
    }
    .to_bytes()
    .map_err(invalid)?;
    bytes.extend(body);
    Ok(bytes)
}

// GfxMovie_MultiPlayerRoom.GenerateRuleValues, TGGame.CheckMatchSettingsRule
// and GameSpecificSettings defaults. INFERRED: MatchSettings.Type/Value
// correspond to RuleType/RuleValue. No flags, map or mode in this request.
fn rules(s: &MatchSettings) -> Option<GameSettings> {
    if s.value < 0 || s.respawn_time < 0 {
        return None;
    }
    let mut game = GameSettings {
        respawn_time: s.respawn_time.into(),
        ..Default::default()
    };
    match s.kind {
        0 if s.value == 0 => (),
        1 => game.time_limit = s.value.into(),
        2 => game.target_rounds = s.value.into(),
        3 => game.target_kills = s.value.into(),
        _ => return None,
    }
    Some(game)
}

impl Dsm {
    pub fn servers(&self) -> Vec<(Ds, DSInfo)> {
        self.0
            .lock()
            .unwrap()
            .peers
            .iter()
            .map(|(&connection, p)| {
                (
                    Ds {
                        connection,
                        unique_id: p.info.unique_id,
                    },
                    p.info.clone(),
                )
            })
            .collect()
    }

    /// A stable target for zone forwarding until disconnect or a new UniqueID.
    pub fn room_server(&self, room_id: u64) -> Option<Ds> {
        self.0
            .lock()
            .unwrap()
            .peers
            .iter()
            .find_map(|(&connection, p)| {
                matches!(p.status, Status::Assigned(Some(id)) if id == room_id).then_some(Ds {
                    connection,
                    unique_id: p.info.unique_id,
                })
            })
    }

    /// Availability check for zone entry points without room settings.
    /// assign() always selects again with the actual map and mode.
    pub(crate) fn preview(&self, key: [u8; 16]) -> Option<GameServerInfo> {
        self.0
            .lock()
            .unwrap()
            .peers
            .values()
            .find(|p| {
                p.info.ds_basic_info.port != 0
                    && (matches!(p.status, Status::Assigned(_))
                        || (matches!(p.status, Status::Idle)
                            && i32::from(p.info.state) == _DS_STATE_READY))
            })
            .map(|p| endpoint(&p.info, key))
    }

    /// Called on the DS reader thread outside registry locks. Queue zone
    /// work here, as a room may be waiting for the next packet on this socket.
    pub fn on_forward(&self, f: impl Fn(Route, &[u8]) + Send + Sync + 'static) {
        self.0.lock().unwrap().callback = Some(Arc::new(f));
    }

    // ID_DSM_FORWARDING_PACKET, Buff[BuffLen], MAX_DSM_FORWARDING_LEN.
    pub fn forward_to_ds(&self, route: Route, bytes: &[u8]) -> io::Result<()> {
        if bytes.len() > MAX_DSM_FORWARDING_LEN as usize {
            return Err(invalid("forward too long"));
        }
        self.send(
            route.ds,
            &DSMForwadingPacket {
                lease_id: route.lease_id,
                game_room_key: route.game_room_key,
                dsid: route.dsid,
                unique_id: route.ds.unique_id,
                buff_len: bytes.len() as i32,
                buff: bytes.iter().map(|&b| b as i8).collect(),
            },
        )
    }

    // DSM2DSControlCmdGrp. NOT DERIVED: no automatic commands or kick.
    pub fn control(&self, ds: Ds, action: Control) -> io::Result<()> {
        let control_cmd = match action {
            Control::RestartGame => CONTROL_CMD_RESTART_GAME,
            Control::Exit => CONTROL_CMD_EXIT,
            Control::CheckRestartGame => CONTROL_CMD_CHECK_RESTART_GAME,
        };
        self.send(
            ds,
            &DSM2DSControlInfo {
                unique_id: ds.unique_id,
                control_cmd,
            },
        )
    }

    fn send(&self, ds: Ds, message: &impl Message) -> io::Result<()> {
        let bytes = packet(message)?;
        let socket = self
            .0
            .lock()
            .unwrap()
            .peers
            .get(&ds.connection)
            .filter(|p| p.info.unique_id == ds.unique_id)
            .map(|p| p.socket.clone())
            .ok_or_else(|| invalid("stale DS"))?;
        let mut socket = socket.lock().unwrap();
        if let Err(e) = socket.write_all(&bytes) {
            let _ = socket.shutdown(Shutdown::Both);
            return Err(e);
        }
        Ok(())
    }

    pub(crate) fn serve(&self, mut stream: TcpStream, timeout: Duration) -> io::Result<()> {
        if stream.peer_addr()?.ip() != Ipv4Addr::LOCALHOST {
            return Err(invalid("synthetic DSM is loopback only"));
        }
        stream.set_write_timeout(Some(timeout))?;
        let socket = Arc::new(Mutex::new(stream.try_clone()?));
        let id = {
            let mut registry = self.0.lock().unwrap();
            registry.next += 1;
            registry.next
        };
        let result = (|| loop {
            let (cmd, body) = read_packet(&mut stream)?;
            self.receive(id, &socket, cmd, &body)?;
        })();
        self.0.lock().unwrap().peers.remove(&id);
        result
    }

    fn receive(
        &self,
        id: u64,
        socket: &Arc<Mutex<TcpStream>>,
        cmd: u16,
        body: &[u8],
    ) -> io::Result<()> {
        let mut registry = self.0.lock().unwrap();
        // TGGame.InitGame, SetServerState, PostLogin. DSBasicInfo.IP comment
        // says DS omits IP. Port is the game UDP port in network order.
        if cmd == DSDSMHeartBeat::CMD {
            let info = DSDSMHeartBeat::from_bytes(body).map_err(invalid)?.ds_info;
            if !(_DS_STATE_READY..=_DS_STATE_ABNORMAL).contains(&i32::from(info.state)) {
                return Err(invalid("unknown DS state"));
            }
            if let Some(peer) = registry.peers.get_mut(&id) {
                if peer.info.unique_id != info.unique_id {
                    peer.status = Status::Idle;
                } else if i32::from(info.state) > _DS_STATE_PLAYING
                    || info.ds_basic_info.port != peer.info.ds_basic_info.port
                    || info.ds_basic_info.game_map != peer.info.ds_basic_info.game_map
                    || info.ds_basic_info.game_mode != peer.info.ds_basic_info.game_mode
                {
                    // INFERRED: never redirect an existing assignment when
                    // a peer changes its endpoint or game without a new ID.
                    peer.status = Status::Unavailable;
                }
                peer.info = info;
            } else {
                registry.peers.insert(
                    id,
                    Peer {
                        info,
                        socket: socket.clone(),
                        status: Status::Idle,
                    },
                );
            }
            return Ok(());
        }
        let peer = registry
            .peers
            .get_mut(&id)
            .ok_or_else(|| invalid("expected DSDSMHeartBeat"))?;
        let ds = Ds {
            connection: id,
            unique_id: peer.info.unique_id,
        };
        match cmd {
            // ResUpdateGameSettings.Result, UniqueID. Only the outstanding
            // request for this connection and generation can wake the room.
            ResUpdateGameSettings::CMD => {
                let res = ResUpdateGameSettings::from_bytes(body).map_err(invalid)?;
                if res.unique_id == ds.unique_id
                    && let Status::Pending(tx) = &peer.status
                {
                    let _ = tx.try_send(res.result);
                }
            }
            // ID_DSM_FORWARDING_PACKET is bidirectional. No zn2ds parsing.
            DSMForwadingPacket::CMD => {
                let p = DSMForwadingPacket::from_bytes(body).map_err(invalid)?;
                if p.unique_id == ds.unique_id
                    && let Some(callback) = registry.callback.clone()
                {
                    drop(registry);
                    let route = Route {
                        ds,
                        lease_id: p.lease_id,
                        game_room_key: p.game_room_key,
                        dsid: p.dsid,
                    };
                    callback(
                        route,
                        &p.buff.into_iter().map(|b| b as u8).collect::<Vec<_>>(),
                    );
                }
            }
            _ => return Err(invalid("unexpected DS command")),
        }
        Ok(())
    }

    /// TGOnlineMultiGameRoom.TGOnlineDelegateHandler_NotifyStartMatch and
    /// TGOnlineDelegateHandler_JoinMatch open GameServerInfo.SAP on success.
    /// INFERRED: choose an idle Ready server already running this map and
    /// mode. DSInfo reports them, ReqUpdateGameSettings cannot change them.
    pub(crate) fn assign(
        &self,
        room: Option<u64>,
        s: &MatchSettings,
        new_match: bool,
        timeout: Duration,
        key: [u8; 16],
    ) -> Option<GameServerInfo> {
        let game_settings = rules(s)?;
        let mut registry = self.0.lock().unwrap();
        let matches = |p: &Peer| {
            let b = &p.info.ds_basic_info;
            b.game_map == i32::from(s.map_id)
                && b.game_mode == s.mode_id
                && b.port != 0
                && (s.map_string.is_empty() || p.info.game_map == s.map_string)
        };
        let existing = registry
            .peers
            .values()
            .find(|p| room.is_some() && matches!(p.status, Status::Assigned(r) if r == room));
        if !new_match {
            return existing
                .filter(|p| matches(p))
                .map(|p| endpoint(&p.info, key));
        }
        if existing.is_some() {
            return None;
        }
        let (&connection, peer) = registry.peers.iter_mut().find(|(_, p)| {
            matches!(p.status, Status::Idle)
                && i32::from(p.info.state) == _DS_STATE_READY
                && matches(p)
        })?;
        let ds = Ds {
            connection,
            unique_id: peer.info.unique_id,
        };
        let (tx, rx) = mpsc::sync_channel(1);
        peer.status = Status::Pending(tx);
        drop(registry);
        // INFERRED: _ERROR_NO_ERROR for the matching UniqueID gates travel.
        // A timeout or partial write leaves the outcome ambiguous. Quarantine
        // that generation until a new UniqueID or disconnect.
        let request = ReqUpdateGameSettings {
            unique_id: ds.unique_id,
            game_settings,
        };
        let result = self
            .send(ds, &request)
            .ok()
            .and_then(|_| rx.recv_timeout(timeout).ok());
        let mut registry = self.0.lock().unwrap();
        let peer = registry.peers.get_mut(&connection)?;
        if peer.info.unique_id != ds.unique_id || !matches!(peer.status, Status::Pending(_)) {
            return None;
        }
        match result {
            Some(_ERROR_NO_ERROR) if matches(peer) => {
                peer.status = Status::Assigned(room);
                Some(endpoint(&peer.info, key))
            }
            Some(code) if code != _ERROR_NO_ERROR => {
                peer.status = Status::Idle;
                None
            }
            _ => {
                peer.status = Status::Unavailable;
                None
            }
        }
    }
}

// INFERRED: interpret the network-order Port field as a Win32 sockaddr
// member. Use only the actual peer IP. NOT DERIVED: DSKey provisioning,
// so keep the operator's existing static client key, never a ticket.
fn endpoint(info: &DSInfo, key: [u8; 16]) -> GameServerInfo {
    GameServerInfo {
        ip: wire_ip(Ipv4Addr::LOCALHOST),
        port: info.ds_basic_info.port.swap_bytes(),
        ds_key: key,
        ..Default::default()
    }
}
