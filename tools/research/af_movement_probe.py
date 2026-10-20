#!/usr/bin/env python3
"""Read-only PH 1.0.0.24 AFDEV movement observation; no injection or game patches.

Run while the affected room is active. Output is JSONL beside this script by
default. Positions/headings identify transitions; samples alone cannot prove
which RPC, trigger, or native function caused a correction.
"""
from __future__ import annotations
import argparse
import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
import struct
import time

IMAGE_BASE = 0x00400000
GWORLD = 0x02066BF8
SERVERMOVE = 0x013A88D0
CONTROLLER_VTABLES = {
    0x01D64720, 0x01D651D8, 0x01D65728, 0x01E24C28,
    0x01E25180, 0x01E256D8, 0x01E25C28, 0x01E42FE0,
}
ANCHORS = {
    0x008EF060: bytes.fromhex("83 EC 14 83 3D A4 E9 05"),
    0x015E0AD0: bytes.fromhex("83 EC 10 8B 44 24"),
    0x00BE82E0: bytes.fromhex("83 EC 5C"),
}


def inspect_patch(read):
    """Identify known live signatures; this is not full executable validation."""
    stub = read(SERVERMOVE, 5)
    guard_va = 0x008F27E3
    guard = read(guard_va, 8)
    pe_offset = struct.unpack_from("<I", read(IMAGE_BASE, 64), 60)[0]
    if not 0 < pe_offset < 0x100000:
        raise ValueError("unexpected PE header offset")
    header = read(IMAGE_BASE + pe_offset, 24)
    if header[:4] != b"PE\0\0":
        raise ValueError("missing live PE signature")
    section_count = struct.unpack_from("<H", header, 6)[0]
    optional_size = struct.unpack_from("<H", header, 20)[0]
    if not 1 <= section_count <= 64 or not 96 <= optional_size <= 1024:
        raise ValueError("unexpected live section table")
    table = read(IMAGE_BASE + pe_offset + 24 + optional_size, section_count * 40)
    sections = []
    for i in range(section_count):
        name = table[i * 40:i * 40 + 8].rstrip(b"\0").decode("ascii", "replace")
        size, rva = struct.unpack_from("<II", table, i * 40 + 8)
        sections.append({"name": name, "va": IMAGE_BASE + rva, "size": size})
    target = None
    state = "unknown"
    if stub == bytes.fromhex("C2 28 00 CC CC"):
        state = "stock-stripped"
    elif stub[0] == 0xE9:
        target = (SERVERMOVE + 5 + struct.unpack_from("<i", stub, 1)[0]) & 0xFFFFFFFF
        head = read(target, 32)
        expected_head = bytes.fromhex(
            "55 8B EC 53 56 57 83 EC 30 8B F1 8B 9E D8 01 00 "
            "00 85 DB 0F 84 56 02 00 00 F3 0F 10 45 08 F3 0F"
        )
        if head == expected_head:
            call_site = read(target + 0x245, 8)
            if (call_site == bytes.fromhex("8B 3E 8B BF CC 04 00 00")
                    and guard == bytes.fromhex("85 ED 0F 84 70 01 00 00")):
                state = "v4-signatures"
            expected_guard = bytes([0xE9]) + struct.pack(
                "<i", target + 0x2D8 - (guard_va + 5)
            ) + bytes.fromhex("90 90 90")
            expected_call = bytes([0xE9]) + struct.pack(
                "<i", 0x2AA - (0x245 + 5)
            ) + bytes.fromhex("90 90 90")
            if (call_site == expected_call and guard in (expected_guard, bytes.fromhex("85 ED 0F 84 70 01 00 00"))
                    and any(x["name"] == ".afm5" and x["va"] == target for x in sections)):
                state = ("v5-candidate-signatures" if guard == expected_guard
                         else "v5-abi-native-signatures")
            launch = next((x for x in sections if x["name"] == ".afl6"), None)
            table = next((x for x in sections if x["name"] == ".afld6"), None)
            if launch and table and call_site == expected_call:
                launch_redirect = b"\xE9" + struct.pack(
                    "<i", launch["va"] - (guard_va + 5)) + b"\x90" * 3
                if (guard == launch_redirect
                        and read(launch["va"], 4) == bytes.fromhex("85 ED 0F 85")):
                    state = "v5-launch-scoped-signatures"
            compact_guard_va = target + 0x310
            compact_redirect = b"\xE9" + struct.pack(
                "<i", compact_guard_va - (guard_va + 5)) + b"\x90" * 3
            if (call_site == expected_call and guard == compact_redirect
                    and any(x["name"] == ".afm5" and x["va"] == target for x in sections)
                    and read(compact_guard_va, 4) == bytes.fromhex("85 ED 0F 85")):
                state = "v5-launch-scoped-signatures"
    launch_version = None
    launch_state_table = None
    if state == "v5-launch-scoped-signatures":
        launch_va = guard_va + 5 + struct.unpack_from("<i", guard, 1)[0]
        launch_state_table = struct.unpack("<I", read(launch_va + 0x14, 4))[0]
        if read(launch_va + 0xC4, 10) == bytes.fromhex("F3 0F 10 5C 24 1C F3 0F 59 DB"):
            # V4 retains V3's vertical-error scalar math but routes its small
            # error branch directly to ACK, preserving server-simulated XY.
            launch_version = (4 if read(launch_va + 0xD5, 2) ==
                              bytes.fromhex("0F 86") else 3)
        else:
            launch_version = (2 if read(launch_va + 0x62, 12) == bytes.fromhex(
                "8B 87 48 01 00 00 8B 4A 0C 89 42 0C") else 1)
    return {
        "patch_state": state, "signatures_only": True,
        "launch_guard_version": launch_version,
        "launch_state_table": f"0x{launch_state_table:08X}" if launch_state_table else None,
        "servermove_entry": stub.hex(),
        "servermove_target": f"0x{target:08X}" if target is not None else None,
        "correction_branch": guard.hex(),
        "image_sections": [x["name"] for x in sections],
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pid", type=int)
    parser.add_argument("--inspect-only", action="store_true", help="print live path and patch signatures, then exit")
    parser.add_argument("--require-v5", action="store_true", help="refuse capture unless live v5 signatures match")
    parser.add_argument("--seconds", type=float, default=90.0)
    parser.add_argument("--interval-ms", type=float, default=20.0)
    parser.add_argument("--raw-pawn", action="store_true",
                        help="also log raw pawn bytes 0x000-0x600 (hex) whenever they change, "
                             "for offline diffing of frozen versus responsive air states")
    parser.add_argument("--capture-movement-keys", action="store_true",
                        help="opt in to logging only A/D/W/S/Space key-down states while a TGame.exe "
                             "client is foreground (no text/other keys captured)")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if os.name != "nt":
        parser.error("Windows only; run beside the live PH AFDEV server")
    if not 0 < args.seconds <= 600:
        parser.error("--seconds must be between 0 and 600")
    if not 10 <= args.interval_ms <= 1000:
        parser.error("--interval-ms must be between 10 and 1000")

    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    psapi = ctypes.WinDLL("psapi", use_last_error=True)
    if args.capture_movement_keys:
        user32 = ctypes.WinDLL("user32", use_last_error=True)
        user32.GetForegroundWindow.argtypes = []
        user32.GetForegroundWindow.restype = wintypes.HWND
        user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
        user32.GetWindowThreadProcessId.restype = wintypes.DWORD
        user32.GetAsyncKeyState.argtypes = [ctypes.c_int]
        user32.GetAsyncKeyState.restype = ctypes.c_short
    kernel.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    kernel.OpenProcess.restype = wintypes.HANDLE
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    kernel.CloseHandle.restype = wintypes.BOOL
    kernel.ReadProcessMemory.argtypes = [
        wintypes.HANDLE, ctypes.c_void_p, ctypes.c_void_p,
        ctypes.c_size_t, ctypes.POINTER(ctypes.c_size_t),
    ]
    kernel.ReadProcessMemory.restype = wintypes.BOOL
    kernel.QueryFullProcessImageNameW.argtypes = [
        wintypes.HANDLE, wintypes.DWORD, wintypes.LPWSTR,
        ctypes.POINTER(wintypes.DWORD),
    ]
    kernel.QueryFullProcessImageNameW.restype = wintypes.BOOL
    psapi.EnumProcesses.argtypes = [
        ctypes.POINTER(wintypes.DWORD), wintypes.DWORD,
        ctypes.POINTER(wintypes.DWORD),
    ]
    psapi.EnumProcesses.restype = wintypes.BOOL

    def image_path(pid):
        handle = kernel.OpenProcess(0x1000, False, pid)
        if not handle:
            return ""
        try:
            size = wintypes.DWORD(32768)
            buf = ctypes.create_unicode_buffer(size.value)
            if kernel.QueryFullProcessImageNameW(handle, 0, buf, ctypes.byref(size)):
                return buf.value
            return ""
        finally:
            kernel.CloseHandle(handle)

    # Only poll movement controls with explicit opt-in and an actual game client
    # in the foreground. AFDEV is the dedicated server, not keyboard evidence.
    focused_client = {"pid": None, "game": False}

    def capture_movement_keys():
        window = user32.GetForegroundWindow()
        owner = wintypes.DWORD()
        if not window:
            return {"foreground_client": False}
        user32.GetWindowThreadProcessId(window, ctypes.byref(owner))
        client_pid = owner.value
        if client_pid != focused_client["pid"]:
            focused_client["pid"] = client_pid
            focused_client["game"] = Path(image_path(client_pid)).name.lower() == "tgame.exe"
        if not focused_client["game"]:
            return {"foreground_client": False}
        return {
            "foreground_client": True,
            "client_pid": client_pid,
            "movement_keys": {
                key: bool(user32.GetAsyncKeyState(code) & 0x8000)
                for key, code in (("A", 0x41), ("D", 0x44), ("W", 0x57),
                                  ("S", 0x53), ("Space", 0x20))
            },
        }

    pid = args.pid
    if pid is None:
        ids = (wintypes.DWORD * 65536)()
        used = wintypes.DWORD()
        if not psapi.EnumProcesses(ids, ctypes.sizeof(ids), ctypes.byref(used)):
            raise ctypes.WinError(ctypes.get_last_error())
        candidates = [
            int(p) for p in ids[:used.value // ctypes.sizeof(wintypes.DWORD)]
            if Path(image_path(p)).name.lower() == "tgame_afdev.exe"
        ]
        if len(candidates) != 1:
            parser.error("expected one TGame_AFDEV.exe; use --pid with a PID from "
                         f"Task Manager (found {candidates})")
        pid = candidates[0]
    executable = image_path(pid)
    if Path(executable).name.lower() != "tgame_afdev.exe":
        parser.error("--pid must identify TGame_AFDEV.exe")

    # VM_READ + QUERY_LIMITED_INFORMATION only; no write or thread access.
    handle = kernel.OpenProcess(0x0010 | 0x1000, False, pid)
    if not handle:
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        def read(address, size):
            if not 0 < address < 0x100000000 or not 0 < size <= 400000:
                raise ValueError("invalid PH read range")
            buf = ctypes.create_string_buffer(size)
            used = ctypes.c_size_t()
            if not kernel.ReadProcessMemory(
                handle, ctypes.c_void_p(address), buf, size, ctypes.byref(used)
            ) or used.value != size:
                raise OSError("process memory unavailable")
            return buf.raw

        def u32(address):
            return struct.unpack("<I", read(address, 4))[0]

        if read(IMAGE_BASE, 2) != b"MZ":
            raise ValueError("unexpected PH image base")
        for address, expected in ANCHORS.items():
            if read(address, len(expected)) != expected:
                raise ValueError(f"unsupported PH native anchor at 0x{address:08X}")
        stub = read(SERVERMOVE, 5)
        if stub != bytes.fromhex("C2 28 00 CC CC") and stub[0] != 0xE9:
            raise ValueError("unsupported ServerMove entry")

        patch = inspect_patch(read)
        print("Live executable:", executable)
        print(json.dumps(patch, indent=2))
        if args.require_v5 and patch["patch_state"] not in ("v5-candidate-signatures", "v5-abi-native-signatures", "v5-launch-scoped-signatures"):
            raise ValueError("live v5 signatures do not match; capture was not started")
        if args.inspect_only:
            return 0

        def actors():
            world = u32(GWORLD)
            if not world:
                return world, []
            level = u32(world + 0x50)
            if not level:
                return world, []
            data, count, capacity = struct.unpack("<III", read(level + 0x3C, 12))
            if count > capacity or count > 100000:
                raise ValueError("invalid persistent-level actor array")
            pointers = struct.unpack("<" + "I" * count, read(data, count * 4)) if count else ()
            controllers = []
            for actor in pointers:
                if not actor:
                    continue
                try:
                    if u32(actor) in CONTROLLER_VTABLES:
                        controllers.append(actor)
                except OSError:
                    continue
            return world, controllers

        raw_last = {}

        def snapshot(controller):
            body = read(controller, 0x458)
            pawn = struct.unpack_from("<I", body, 0x1D8)[0]
            row = {
                "controller": f"0x{controller:08X}",
                "vtable": f"0x{struct.unpack_from('<I', body)[0]:08X}",
                "pawn": f"0x{pawn:08X}",
                "acknowledged_pawn": f"0x{struct.unpack_from('<I', body, 0x390)[0]:08X}",
                "controller_rotation": struct.unpack_from("<iii", body, 0x60),
                "move_timestamp": struct.unpack_from("<f", body, 0x3F8)[0],
                "server_move_time": struct.unpack_from("<f", body, 0x400)[0],
                "last_correction_world_time": struct.unpack_from("<f", body, 0x3FC)[0],
                "pending_adjustment": {
                    "timestamp": struct.unpack_from("<f", body, 0x424)[0],
                    "physics": body[0x428],
                    "position": struct.unpack_from("<fff", body, 0x42C),
                    "velocity": struct.unpack_from("<fff", body, 0x438),
                    "base": f"0x{struct.unpack_from('<I', body, 0x444)[0]:08X}",
                    "floor": struct.unpack_from("<fff", body, 0x448),
                    "ack_good_move": bool(body[0x454]),
                },
                "pressed_jump": bool(struct.unpack_from("<I", body, 0x384)[0] & 2),
            }
            if patch.get("launch_state_table"):
                try:
                    table = read(int(patch["launch_state_table"], 16), 1024)
                    record = next((i for i in range(0, 1024, 16)
                                   if struct.unpack_from("<II", table, i) == (controller, pawn)), None)
                    row["launch_protection"] = (
                        bool(struct.unpack_from("<I", table, record + 8)[0])
                        if record is not None else False)
                    if record is not None and patch.get("launch_guard_version") in (2, 3):
                        row["guard_previous_vz"] = struct.unpack_from("<f", table, record + 12)[0]
                except OSError as exc:
                    row["launch_state_read_error"] = str(exc)
            if pawn:
                p = read(pawn, 0x2B8)
                row.update(
                    pawn_vtable=f"0x{struct.unpack_from('<I', p)[0]:08X}",
                    position=struct.unpack_from("<fff", p, 0x54),
                    pawn_rotation=struct.unpack_from("<iii", p, 0x60),
                    physics=p[0x94],
                    jump_z=struct.unpack_from("<f", p, 0x2A8)[0],
                    air_control=struct.unpack_from("<f", p, 0x2B4)[0],
                    ground_speed=struct.unpack_from("<f", p, 0x294)[0],
                    air_speed=struct.unpack_from("<f", p, 0x29C)[0],
                    custom_time_dilation=struct.unpack_from("<f", p, 0x90)[0],
                    acceleration=struct.unpack_from("<fff", p, 0x14C),
                    velocity=struct.unpack_from("<fff", p, 0x140),
                )
                if args.raw_pawn:
                    try:
                        raw = read(pawn, 0x600)
                        # Volatile fields change every tick; mask them so only state/flag changes log.
                        masked = bytearray(raw)
                        for lo, hi in ((0x54, 0x6C), (0x140, 0x158)):
                            masked[lo:hi] = bytes(hi - lo)
                        if raw_last.get(pawn) != bytes(masked):
                            raw_last[pawn] = bytes(masked)
                            row["pawn_raw_hex"] = raw.hex()
                    except OSError as exc:
                        row["pawn_raw_read_error"] = str(exc)
                heading = (row["controller_rotation"][1] - row["pawn_rotation"][1]) & 0xFFFF
                row["heading_difference_degrees"] = min(heading, 65536 - heading) * 360 / 65536
            if args.capture_movement_keys:
                row.update(capture_movement_keys())
            return row

        output = args.output or Path(__file__).resolve().with_name(
            "af_movement_" + time.strftime("%Y%m%d_%H%M%S") + f"_{pid}.jsonl"
        )
        output.parent.mkdir(parents=True, exist_ok=True)
        began = time.monotonic()
        refresh_at = began
        controllers = []
        world = 0
        samples = 0
        errors = 0
        print(f"Read-only capture: PID {pid}, {args.seconds:g}s -> {output}")
        print("Reproduce the jump pad and purchase while facing backward.")
        with output.open("x", encoding="utf-8", buffering=1) as log:
            def emit(row):
                log.write(json.dumps(row, allow_nan=True) + "\n")
            emit({
                "event": "start", "pid": pid, "build": "PH 1.0.0.24",
                "interval_ms": args.interval_ms, "executable": executable, **patch,
                "movement_keys_opt_in": args.capture_movement_keys,
                "limitations": "sampling only; queued adjustment is not proof of RPC transmission; no event-hook or causal attribution",
            })
            try:
                while time.monotonic() - began < args.seconds:
                    now = time.monotonic()
                    try:
                        if now >= refresh_at:
                            world, controllers = actors()
                            refresh_at = now + 0.5
                            emit({"event": "controllers", "t": now - began,
                                  "world": f"0x{world:08X}",
                                  "controllers": [f"0x{x:08X}" for x in controllers]})
                        for controller in controllers:
                            try:
                                row = snapshot(controller)
                                emit({"event": "sample", "t": time.monotonic() - began, **row})
                                samples += 1
                            except (OSError, ValueError, struct.error):
                                errors += 1
                    except (OSError, ValueError, struct.error):
                        errors += 1
                    time.sleep(args.interval_ms / 1000)
            except KeyboardInterrupt:
                pass
            emit({"event": "end", "samples": samples, "read_errors": errors})
        print(f"Saved {samples} samples ({errors} transient read failures): {output}")
        if not samples:
            print("No supported controllers observed. Create/join the affected room and rerun.")
            return 2
        return 0
    finally:
        kernel.CloseHandle(handle)

if __name__ == "__main__":
    raise SystemExit(main())

