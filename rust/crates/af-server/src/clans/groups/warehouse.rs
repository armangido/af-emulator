//! TGTeamRoomController.OnDataChanged / OnErrorOccur consume the result.
//! INFERRED: index as room ID, return open prefix in mapping order,
//! StoreRoomCount is open length, EUpdatePropertyType_CLANSTOREPROP A00A
//! after B0A5/B0A7. Store GIDs are opaque. Draw allocates a new player GID.
//! NOT DERIVED: no contribution tariff or donation reward is given. No
//! contribution or wallet changes. No stack/bundle or shop transfers.
//! No observed quota semantics for MAX_CLANSTORE_PLAYER_PROP_COUNT.
//! TGame.exe tests CLAN_ERR_SUCC (9000) for prop list at 0x157e062,
//! draw at 0x157e742, donate at 0x15767ec, move at 0x156655b and auth
//! at 0x156662b. Draw looks up the stock GID at 0x157e75a. Donate reads
//! total at 0x1576801 and gain at 0x15768bb.
use super::*;
use crate::ZoneSession;
use af_game::{Cost, Prop, inventory::Inventory};
use af_proto::ids::update_op;
use af_store::clan_warehouse::Transfer;

// Default__TGOnlineTeamData.TGWareHouseMappings (Mall, Bag 1..5), 50 each.
// TGTeamRoomController.ReqWareHouseProps opens the shop separately.
const UNLOCK: [u8; 6] = [1, 1, 2, 3, 4, 4];
fn open_count(level: u8) -> u16 {
    UNLOCK.iter().take_while(|&&v| v <= level).count() as u16
}
fn storage(room: u16, count: u16) -> bool {
    room > 0 && room < count
}

fn info(p: &Prop) -> ClanStorePropInfo {
    ClanStorePropInfo {
        gid: p.gid,
        item_id: p.item_id,
        obtain_time: p.obtained_at,
        avaiable_hour: if p.is_permanent() { -1 } else { p.avail_hours },
        ctrb_price: 0,
    }
}

impl ZoneService {
    // GfxMovie_AvatarRoom.DonateItem rejects nonnegative remaining hours
    // below Default__TGOnlineLocalPlayerData.AvaiableHourByDonate_Min (2).
    // INFERRED: accept only independent droppable inventory, preserve expiry.
    fn donate(
        &mut self,
        a: Actor,
        s: &mut ZoneSession,
        r: C2ZN_ReqDonateProp,
        count: u16,
    ) -> Result<Vec<AppFrame>> {
        let fail = || {
            reply(ZN2C_ResDonateProp {
                result: if a.clan == 0 { NO_CLAN } else { FAIL } as u16,
                ..Default::default()
            })
        };
        let now = self.now();
        let gid = s.ids.to_canonical(r.gid);
        let Some(p) = s.state.prop(gid) else {
            return fail();
        };
        if !storage(r.store_room_id.into(), count)
            || gid == 0
            || s.ids.to_wire(gid) != r.gid
            || !p.in_storage()
            || p.is_expired(now)
            || gid == s.state.current_bag_gid
            || gid == s.state.current_role_gid
            || s.state.props.iter().any(|q| q.owner_gid == gid)
            || !self
                .catalog
                .item(p.item_id)
                .is_some_and(|i| i.droppable && !i.default_item && i.stack_num <= 1)
            || self.catalog.is_role(p.item_id)
            || self.catalog.is_bag(p.item_id)
            || (p.expires_at > 0 && p.expires_at.saturating_sub(now) < 2 * 3600)
            || (p.avail_hours > 0 && (p.expires_at == 0 || p.avail_hours < 2))
        {
            return fail();
        }
        let mut after = s.state.clone();
        let gone = Inventory::new(&mut after, &self.catalog).remove_tree(&[gid]);
        if gone.len() != 1
            || !self.store.transfer_stock(
                a.clan,
                &s.state,
                &after,
                Transfer::Donate {
                    room: r.store_room_id,
                    prop: p,
                },
                now,
            )?
        {
            return fail();
        }
        s.state = after;
        let mut out = reply(ZN2C_ResDonateProp {
            result: SUCC as u16,
            ..Default::default()
        })?;
        out.extend(self.update_frames(
            s,
            CLAN_STORE_PROP,
            update_op::DEL,
            &gone,
            Cost::default(),
        )?);
        Ok(out)
    }

    // TGTeamRoomController.OnDrawPropInWareHouse and GetWareHouseDetailInfoByPage
    // compare script MemberPost <= nUseRight (not ECLANROLE).
    fn draw(
        &mut self,
        a: Actor,
        s: &mut ZoneSession,
        gid: u64,
        count: u16,
    ) -> Result<Vec<AppFrame>> {
        let fail = |code: i32| {
            reply(ZN2C_ResDrawProp {
                result: code as u16,
                ..Default::default()
            })
        };
        if a.clan == 0 {
            return fail(NO_CLAN);
        }
        let now = self.now();
        let Some((room, p)) = self
            .store
            .clan_stock(a.clan, now)?
            .into_iter()
            .find(|(_, p)| p.gid == gid)
        else {
            return fail(FAIL);
        };
        let rank = extra::post(a.role).0;
        if !storage(room.into(), count) || rank == 0 || rank > self.store.room_post(a.clan, room)? {
            return fail(NO_PRIORITY);
        }
        let mut after = s.state.clone();
        let mut item = p.clone();
        item.gid = after.alloc_gid(s.ids.template_uin);
        after.props.push(item.clone());
        Inventory::new(&mut after, &self.catalog).normalize();
        if after.prop(item.gid) != Some(&item)
            || !self.store.transfer_stock(
                a.clan,
                &s.state,
                &after,
                Transfer::Draw { room, stock: &p },
                now,
            )?
        {
            return fail(FAIL);
        }
        s.state = after;
        let mut out = reply(ZN2C_ResDrawProp {
            result: SUCC as u16,
            prop: info(&p),
            ..Default::default()
        })?;
        out.extend(self.update_frames(
            s,
            CLAN_STORE_PROP,
            update_op::ADD,
            &[item],
            Cost::default(),
        )?);
        Ok(out)
    }

    pub(super) fn warehouse(
        &mut self,
        a: Actor,
        c: &mut Client,
        req: &ClientFrame,
    ) -> Result<Vec<AppFrame>> {
        let body = &req.frame.body;
        let count = if a.clan == 0 {
            0
        } else {
            open_count(record().level)
        };
        let s = c.session.as_mut().expect("session opened");
        match req.frame.cmd {
            // TGTeamRoomController.ReqWarehouseList / OnDataChanged_WarehouseList.
            C2ZN_ReqClanStores::CMD => {
                let _: C2ZN_ReqClanStores = decode(body)?;
                let mut store_room = vec![];
                let stock = self.store.clan_stock(a.clan, self.now())?;
                for id in 0..count as u8 {
                    store_room.push(ClanStoreRoomInfo {
                        id,
                        store_role: self.store.room_post(a.clan, id)?.into(),
                        capacity: MAX_CLANSTORE_ROOM_PROP_COUNT as i32,
                        prop_count: stock.iter().filter(|(room, _)| id == *room).count() as i32,
                    });
                }
                reply(ZN2C_ResClanStores {
                    result: a.member() as u16,
                    store_room_count: count,
                    store_room,
                })
            }
            // TGTeamRoomController.ReqWareHouseProps / OnDataChanged_WarehouseProps.
            C2ZN_ReqStoreProps::CMD => {
                let r: C2ZN_ReqStoreProps = decode(body)?;
                let mut result = a.member();
                let mut prop = vec![];
                if storage(r.store_room_id.into(), count) {
                    for (room, p) in self.store.clan_stock(a.clan, self.now())? {
                        if room == r.store_room_id {
                            prop.push(info(&p))
                        }
                    }
                } else if result == SUCC {
                    result = FAIL
                }
                reply(ZN2C_ResStoreProps {
                    result: result as u16,
                    store_room_id: r.store_room_id,
                    store_room_count: count,
                    count: prop.len() as u16,
                    prop,
                })
            }
            C2ZN_ReqDonateProp::CMD => self.donate(a, s, decode(body)?, count),
            C2ZN_ReqDrawProp::CMD => self.draw(a, s, decode::<C2ZN_ReqDrawProp>(body)?.gid, count),
            // TGTeamRoomController.ManageShiftProp and GetWareHouseDetailInfoByPage:
            // captain and two open non-shop warehouses. Level one has only Bag 1.
            C2ZN_ReqMoveProp::CMD => {
                let r: C2ZN_ReqMoveProp = decode(body)?;
                let result = if a.clan == 0 {
                    NO_CLAN
                } else if a.role != clan_role::CAPTAIN {
                    NO_PRIORITY
                } else if storage(r.old_room_id, count)
                    && storage(r.new_room_id, count)
                    && self.store.move_stock(
                        a.clan,
                        r.gid,
                        r.old_room_id,
                        r.new_room_id,
                        self.now(),
                    )?
                {
                    SUCC
                } else {
                    FAIL
                };
                reply(ZN2C_ResMoveProp {
                    result: result as u16,
                    old_room_id: r.old_room_id,
                    new_room_id: r.new_room_id,
                })
            }
            // TGTeamRoomController.bCanManagerWarehouse, OnSetWareHouseUseRight,
            // OnNotifyMemberStateChange. Post_None and sentinels are not ranks.
            C2ZN_ReqSetStoreRoomAuth::CMD => {
                let r: C2ZN_ReqSetStoreRoomAuth = decode(body)?;
                let mut result = a.check(a.uin.into(), Some(19));
                if result == SUCC {
                    if r.store_room_id >= count || !(1..=6).contains(&r.store_role) {
                        result = FAIL
                    } else {
                        self.store
                            .set_room_post(a.clan, r.store_room_id as u8, r.store_role)?;
                        // TGame.exe 0x155ee38..6b writes the requested script post.
                        // DealWithMemberStateChange 0x158c1cc, 0x158c2fa and
                        // 0x158c518..520 use A.GroupID as room and A.MemberPost
                        // as access. INFERRED: encode that post as ECLANROLE
                        // in PlayerInfoA, without changing the captain's rank.
                        if let Some(mut member) = self.member_of(a.clan, a.uin)? {
                            member.group_id = r.store_room_id as u8;
                            member.role = (clan_role::CAPTAIN..=clan_role::HONORARYCAPTAIN)
                                .find(|&role| extra::post(role).0 == r.store_role)
                                .expect("validated script post");
                            self.refresh_members(
                                a.clan,
                                ECLANPLAYERREFRESH_SETSTOREAUTH,
                                &member,
                                None,
                                &[],
                            )?;
                        }
                    }
                }
                reply(ZN2C_ResSetStoreRoomAuth {
                    result: result as u16,
                    store_room_id: r.store_room_id,
                    store_role: r.store_role,
                })
            }
            _ => Err(ZoneError::Unhandled(req.frame.cmd)),
        }
    }
}
