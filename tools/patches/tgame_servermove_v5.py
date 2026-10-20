#!/usr/bin/env python3
"""Install the PH ServerMove-v5 correction-ABI candidate on a local AFDEV copy.

This tool never distributes a game executable. It operates only on the user's
own TGame_AFDEV.exe and validates build-specific native anchors before writing.
"""
from __future__ import annotations

import argparse
import base64
import hashlib
import json
import os
import shutil
import struct
from pathlib import Path

IMAGE_BASE = 0x00400000
SERVERMOVE_STUB = 0x013A88D0
CORRECTION_IMPL = 0x008F2620
MOVEAUTO_IMPL = 0x008F24B0
PZ_MOVE_SELECTOR = 0x0162AA20
PZ_PWSM_IMPL = 0x0162ABB0
PZ_DIRECT_BASE_CALL = 0x0162ACC4
SECTION_NAME = b".afm5\0\0\0"
SECTION_CHARS = 0x60000020
BRIDGE_LEN = 639
STOCK_STUB = bytes.fromhex("C2 28 00 CC CC")
CORRECTION_BRANCH = 0x008F27E3
CORRECTION_ORIGINAL = bytes.fromhex("85 ED 0F 84 70 01 00 00")
CORRECTION_GUARD_OFFSET = 0x2D8

# Exact 639-byte v4 body produced by the validated reconstruction at VA 0x025BE000.
# Internal branches are position-independent. The six external CALL rel32 operands
# and three absolute references to the embedded acceleration scale are
# regenerated for the actual .afm4 VA before installation.
_BRIDGE_TEMPLATE = base64.b64decode(
    "VYvsU1ZXg+wwi/GLntgBAACF2w+EVgIAAPMPEEUI8w8QjvgDAAAPL8gPg0ACAACLhpADAAA7ww+EQgAAAA9XwPMPEUXw8w8RRezzDxFF6Ild0GoAjUXQUGoA/zU8PwYC/zU4PwYCi87ok8Dy/VCLBouAIAEAAIvO/9DpNgAAAPMPEEUM8w9ZBXviWwLzDxFF8PMPEEUQ8w9ZBXviWwLzDxFF7PMPEEUU8w9ZBXviWwLzDxFF6PMPEEUI8w9chvgDAADzD12GiAMAAPMPEUXk/3Xki87ohw8z/oXAD4UNAAAAD1fA8w8RReTpEgAAAPMPEEXk8w9Zg5AAAADzDxFF5ItFCImG+AMAAIsN+GsGAoXJD4Q+AAAA6GRYfv7ZXeCLReCJhgAEAACLRfAl////f4tN7IHh////fwvBi03ogeH///9/C8EPhAkAAACLReCJhhAEAACLRSyL0CX//wAAweoQagBSUIvO6HOhYv6LhpADAAA7ww+F9AAAAIuGYAAAAA+2i5QAAACD+QEPhBEAAACD+QIPhAgAAACJRdzpBQAAADPAiUXci4ZkAAAAiUXYi0UoJf8AAADB4AiJRdT/deT/ddT/ddj/ddyLy+j/KAL/8w8QReQPV9IPL8IPhmMAAACLDfhrBgKFyQ+EVQAAAGoA6Knfff6FwA+ERgAAAIO4rAMAAAAPhTkAAACLlmgAAAArVdRSi45kAAAAK03YUYuGYAAAACtF3FD/dej/dez/dfD/dST/deSLBou40AQAAIvO/9eLPou/zAQAAP91LP91KP91JP91IP91HP91GP91FP91EP91DP91CIvO/9eDxDBfXluL5V3CKADNzMw9"
)

_EXTERNAL_CALLS = {
    0x068: 0x004EA100,  # UFunction resolver (GivePawn)
    0x0D4: 0x008EF060,  # CheckSpeedHack
    0x117: 0x00DA3980,  # World TimeSeconds
    0x168: 0x00BE82E0,  # AActor::SetRotation
    0x1CC: 0x015E0AD0,  # FaceRotation thunk
    0x1F2: 0x00D9C1A0,  # UWorld::GetWorldInfo
}

# MULSS xmm0, [absolute-address] operands referring to the trailing float 0.1.
# These are absolute addresses, unlike the relative internal branches above.
_TEMPLATE_VA = 0x025BE000
_ACCEL_SCALE_OFFSET = 0x27B
_ACCEL_SCALE_INSTRUCTIONS = (0x084, 0x096, 0x0A8)

KNOWN_VTABLES = {
    "TGPlayerController": (0x01D64720, MOVEAUTO_IMPL, SERVERMOVE_STUB),
    "TGPVPPlayerController": (0x01D651D8, MOVEAUTO_IMPL, SERVERMOVE_STUB),
    "TGTeamPlayerController": (0x01D65728, MOVEAUTO_IMPL, SERVERMOVE_STUB),
    "PVEPlayerController": (0x01E24C28, MOVEAUTO_IMPL, SERVERMOVE_STUB),
    "TGMechaPlayerController": (0x01E25180, MOVEAUTO_IMPL, SERVERMOVE_STUB),
    "TGAIGamePlayerController": (0x01E256D8, MOVEAUTO_IMPL, SERVERMOVE_STUB),
    "PZPlayerControllerBase": (0x01E25C28, PZ_MOVE_SELECTOR, PZ_PWSM_IMPL),
    "TGBioPlayerController": (0x01E42FE0, MOVEAUTO_IMPL, SERVERMOVE_STUB),
}


def _align(value: int, alignment: int) -> int:
    if alignment <= 0 or alignment & (alignment - 1):
        raise RuntimeError(f"invalid alignment 0x{alignment:X}")
    return (value + alignment - 1) & ~(alignment - 1)


def _sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


class PE32:
    def __init__(self, data: bytes):
        self.data = data
        if len(data) < 0x400 or data[:2] != b"MZ":
            raise RuntimeError("not an MZ executable")
        self.pe = struct.unpack_from("<I", data, 0x3C)[0]
        if data[self.pe:self.pe + 4] != b"PE\0\0":
            raise RuntimeError("missing PE signature")
        self.coff = self.pe + 4
        self.machine = struct.unpack_from("<H", data, self.coff)[0]
        self.nsec = struct.unpack_from("<H", data, self.coff + 2)[0]
        self.opt_size = struct.unpack_from("<H", data, self.coff + 16)[0]
        self.opt = self.coff + 20
        self.magic = struct.unpack_from("<H", data, self.opt)[0]
        if self.machine != 0x14C or self.magic != 0x10B:
            raise RuntimeError("expected PE32/i386")
        self.image_base = struct.unpack_from("<I", data, self.opt + 28)[0]
        self.section_alignment = struct.unpack_from("<I", data, self.opt + 32)[0]
        self.file_alignment = struct.unpack_from("<I", data, self.opt + 36)[0]
        self.size_of_code = struct.unpack_from("<I", data, self.opt + 4)[0]
        self.size_of_image = struct.unpack_from("<I", data, self.opt + 56)[0]
        self.size_of_headers = struct.unpack_from("<I", data, self.opt + 60)[0]
        self.sec_table = self.opt + self.opt_size
        self.sections = []
        for i in range(self.nsec):
            offset = self.sec_table + i * 40
            name = data[offset:offset + 8].rstrip(b"\0").decode("latin1", "replace")
            vsize, rva, raw_size, raw = struct.unpack_from("<IIII", data, offset + 8)
            chars = struct.unpack_from("<I", data, offset + 36)[0]
            self.sections.append({
                "name": name,
                "header": offset,
                "vsize": vsize,
                "rva": rva,
                "raw_size": raw_size,
                "raw": raw,
                "chars": chars,
            })

    def va_to_raw(self, va: int) -> int:
        rva = va - self.image_base
        for section in self.sections:
            span = max(section["vsize"], section["raw_size"])
            if section["rva"] <= rva < section["rva"] + span:
                delta = rva - section["rva"]
                if delta >= section["raw_size"]:
                    raise RuntimeError(f"VA 0x{va:08X} is virtual-only")
                return section["raw"] + delta
        raise RuntimeError(f"VA 0x{va:08X} is not file-backed")

    def u32(self, va: int) -> int:
        return struct.unpack_from("<I", self.data, self.va_to_raw(va))[0]


def _v4_body_for(code_va: int) -> bytes:
    code = bytearray(_BRIDGE_TEMPLATE)
    if len(code) != BRIDGE_LEN:
        raise RuntimeError("embedded ServerMove-v4 bridge length mismatch")
    for insn_off, target in _EXTERNAL_CALLS.items():
        if code[insn_off] != 0xE8:
            raise RuntimeError(f"embedded CALL opcode mismatch at +0x{insn_off:X}")
        disp = target - (code_va + insn_off + 5)
        struct.pack_into("<i", code, insn_off + 1, disp)
    if code[_ACCEL_SCALE_OFFSET:] != struct.pack("<f", 0.1):
        raise RuntimeError("embedded acceleration scale mismatch")
    for insn_off in _ACCEL_SCALE_INSTRUCTIONS:
        if code[insn_off:insn_off + 4] != bytes.fromhex("F3 0F 59 05"):
            raise RuntimeError("embedded acceleration MULSS opcode mismatch")
        if struct.unpack_from("<I", code, insn_off + 4)[0] != (
            _TEMPLATE_VA + _ACCEL_SCALE_OFFSET
        ):
            raise RuntimeError("embedded acceleration scale reference mismatch")
        struct.pack_into("<I", code, insn_off + 4, code_va + _ACCEL_SCALE_OFFSET)
    return bytes(code)



def _bridge_for(code_va: int) -> bytes:
    """Keep v4 simulation, but call the distinct PH correction ABI correctly.

    Reflection and execServerMoveHandleClientError prove:
      TimeStamp, FVector Accel, FVector ClientLoc, UBOOL MoveAutonomousDone,
      FLOAT ClientDeltTime, FLOAT MovingScale.
    The final three arguments are NOT MoveFlags, ClientRoll, and View.
    The two optional floats use simulated delta and the default scale 0.
    """
    code = bytearray(_v4_body_for(code_va))
    # -0x34 lies in the existing 0x30-byte local allocation below saved registers;
    # v4 uses through -0x30. It is separate from GivePawn's temporary parameters.
    while len(code) % 16:
        code.append(0xCC)

    def emit(data: bytes) -> int:
        at = len(code)
        code.extend(data)
        return at

    def jump_to(offset: int) -> None:
        at = len(code)
        emit(bytes.fromhex("E9") + struct.pack("<i", offset - (at + 5)))

    def redirect(at: int, target: int, expected: bytes) -> None:
        if bytes(code[at:at + len(expected)]) != expected:
            raise RuntimeError(f"v5 trampoline anchor mismatch at +0x{at:X}")
        code[at:at + len(expected)] = (
            bytes.fromhex("E9") + struct.pack("<i", target - (at + 5))
            + bytes.fromhex("90") * (len(expected) - 5)
        )

    # Initialize after the initial timestamp guards, preserving the loader's
    # existing 32-byte entry signature. Replay the displaced compare exactly.
    init = emit(bytes.fromhex("C7 45 CC 00 00 00 00 8B 86 90 03 00 00 3B C3"))
    jump_to(0x037)

    moved = emit(bytes.fromhex(
        "8B B8 D0 04 00 00"  # mov edi,[eax+4D0]
        "8B CE FF D7"        # thiscall MoveAutonomous; callee pops 32 bytes
        "C7 45 CC 01 00 00 00"  # simulation completed
    ))
    moved_exit = emit(bytes.fromhex("E9 00 00 00 00"))

    correction = emit(bytes.fromhex(
        "8B 3E 8B BF CC 04 00 00"  # virtual correction slot unchanged
        "6A 00"                    # MovingScale: optional default float 0
        "FF 75 E4"                 # ClientDeltTime: simulated delta
        "FF 75 CC"                 # MoveAutonomousDone: explicit UBOOL
        "FF 75 20 FF 75 1C FF 75 18"  # original ClientLoc z,y,x
        "FF 75 E8 FF 75 EC FF 75 F0"  # decoded Accel z,y,x
        "FF 75 08"                 # TimeStamp
        "8B CE FF D7"              # thiscall; correction pops 40 bytes
    ))
    jump_to(0x26F)
    struct.pack_into("<i", code, moved_exit + 1, correction - (moved_exit + 5))
    redirect(0x02F, init, bytes.fromhex("8B 86 90 03 00 00 3B C3"))
    redirect(0x23B, moved, bytes.fromhex("8B B8 D0 04 00 00"))
    redirect(0x245, correction, bytes.fromhex("8B 3E 8B BF CC 04 00 00"))
    if len(code) != CORRECTION_GUARD_OFFSET:
        raise RuntimeError("v5 correction guard offset changed")

    def external(opcode: bytes, target: int) -> None:
        at = len(code)
        emit(opcode + struct.pack("<i", target - (code_va + at + len(opcode) + 4)))

    # The shipped PH correction routine can fall through to client-location
    # adoption. After authoritative simulation, select its existing adjustment
    # path using its own squared-error tolerance (the native float 3.0).
    # ESP and XMM0 here belong to the native correction frame, NOT our wrapper.
    emit(bytes.fromhex("85 ED"))
    external(bytes.fromhex("0F 85"), 0x008F27EB)  # preserve native forced adjustment
    emit(bytes.fromhex("80 7C 24 4C 00"))  # MoveAutonomousDone argument
    legacy_branch = emit(bytes.fromhex("0F 84 00 00 00 00"))
    emit(bytes.fromhex("0F 2F 05 84 3E A1 01"))
    external(bytes.fromhex("0F 86"), 0x008F2AF2)  # small error: native good-move ACK
    external(bytes.fromhex("E9"), 0x008F27EB)     # discrepancy: native adjustment
    legacy = len(code)
    emit(bytes.fromhex("85 ED"))
    external(bytes.fromhex("0F 84"), 0x008F295B)  # unchanged no-simulation path
    external(bytes.fromhex("E9"), 0x008F27EB)
    struct.pack_into("<i", code, legacy_branch + 2, legacy - (legacy_branch + 6))
    return bytes(code)


def _correction_redirect(code_va: int) -> bytes:
    return (bytes.fromhex("E9") + struct.pack(
        "<i", code_va + CORRECTION_GUARD_OFFSET - (CORRECTION_BRANCH + 5)
    ) + bytes.fromhex("90 90 90"))


# Assembly source: tools/research/servermove_launch_guard_x86.S.
# PH reflection: Pawn.JumpZ +0x2A8; native MoveAutonomous maps input
# bit 0x20 to controller +0x384 bit 0x02. A boost is inferred, not a pad hook.
# Launch-scoped candidate. New installs reuse .afm5 padding and a zero-filled
# virtual tail; the combined section is RWX. Legacy split RX/RW sections are
# still recognized. No runtime allocation or game field writes.
_LAUNCH_V1_TEMPLATE = bytes.fromhex("85ed0f85fcffffff85ff0f84b3000000505152ba44332211b94000000031c039327427837a0800750685c0750289d083c210e2eb85c00f848400000089c28932897a04c7420800000000397a04740a897a04c742080000000080bf94000000027409c7420800000000eb55807c245800744ef6868403000002752a8b87a802000085c07e203d0000807f73198b8f4801000081f90000807f730b39c17e07c7420801000000837a080074155a59580f2f05843ea1010f86fcffffffe9fcffffff5a595885ed0f84fcffffffe9fcffffff")
_LAUNCH_V1_RELOCS = {0x04: 0x008F27EB, 0xB7: 0x008F2AF2,
                  0xBC: 0x008F27EB, 0xC7: 0x008F295B, 0xCC: 0x008F27EB}

_LAUNCH_V2_TEMPLATE = bytes.fromhex("85ed0f85fcffffff85ff0f84c9000000505152ba44332211b94000000031c039327424837a0800750685c0750289d083c210e2eb85c00f849a00000089c28932897a0483620800397a047407897a048362080080bf9400000002740683620800eb748b87480100008b4a0c89420c807c2458007461f6868403000002741685c07e393b87a80200007f3139c87e2d83620800eb428b87a802000085c07e1d3d0000807f73168b8f4801000081f90000807f730839c17e04834a0801837a080074155a59580f2f05843ea1010f86fcffffffe9fcffffff5a595885ed0f84fcffffffe9fcffffff")
_LAUNCH_V2_RELOCS = {0x04: 0x008F27EB, 0xCD: 0x008F2AF2,
                  0xD2: 0x008F27EB, 0xDD: 0x008F295B, 0xE2: 0x008F27EB}

_LAUNCH_TEMPLATE = bytes.fromhex("85ed0f85fcffffff85ff0f84cf000000505152ba44332211b94000000031c039327424837a0800750685c0750289d083c210e2eb85c00f84a000000089c28932897a0483620800397a047407897a048362080080bf9400000002740683620800eb7a8b87480100008b4a0c89420c807c2458007467f6868403000002741685c07e393b87a80200007f3139c87e2d83620800eb488b87a802000085c07e1d3d0000807f73168b8f4801000081f90000807f730839c17e04834a0801837a0800741b5a5958f30f105c241cf30f59db0f2f1d843ea1017608e9fcffffff5a595885ed0f84fcffffffe9fcffffff")
_LAUNCH_RELOCS = {0x04: 0x008F27EB, 0xD8: 0x008F27EB,
                  0xE3: 0x008F295B, 0xE8: 0x008F27EB}


def _launch_v4_template() -> bytes:
    """Keep authoritative XY during protected flight without forcing XY fixes.

    Revision 3 takes native client-location adoption when vertical error is
    small, creating periodic XY snapback during the captured trampoline flight.
    Choose native good-move ACK instead; retain native server adjustment for
    large vertical errors. Other flight states and native forced fixes are
    unchanged. The four added bytes exactly fill compact .afm5 code padding.
    """
    out = bytearray(_LAUNCH_TEMPLATE)
    if len(out) != 236 or out[0xD5:0xD7] != b"\x76\x08":
        raise RuntimeError("unexpected launch-v3 anchor")
    branches = {
        0x0C: (4, 0xDF),  # no pawn -> native tail
        0x38: (4, 0xDC),  # state table full -> fallback
        0x61: (1, 0xDC),  # non-falling -> fallback
        0x74: (1, 0xDC),  # no simulation -> fallback
        0x93: (1, 0xDC),  # ordinary re-jump -> fallback
        0xC0: (1, 0xDC),  # no protected flight -> fallback
    }
    for at, (width, expected_target) in branches.items():
        disp = int.from_bytes(out[at:at + width], "little", signed=True)
        if at + width + disp != expected_target:
            raise RuntimeError(f"launch-v3 branch +0x{at:X} target mismatch")
        out[at:at + width] = (disp + 4).to_bytes(width, "little", signed=True)
    out[0xD5:0xD7] = b"\x0F\x86\xFC\xFF\xFF\xFF"
    if len(out) != 240 or out[0xD5:0xD7] != b"\x0F\x86":
        raise RuntimeError("launch-v4 guard does not fit compact code slot")
    return bytes(out)


_LAUNCH_V4_TEMPLATE = _launch_v4_template()
_LAUNCH_V4_RELOCS = {
    0x04: 0x008F27EB,  # native forced adjustment
    0xD7: 0x008F2AF2,  # small vertical error: ACK without adopting client XY
    0xDC: 0x008F27EB,  # large vertical error: native server adjustment
    0xE7: 0x008F295B,  # unchanged no-simulation path
    0xEC: 0x008F27EB,  # unchanged native forced adjustment
}


def _launch_guard(code_va: int, state_va: int, legacy=False, version=None) -> bytes:
    # v4 is retained for verification and exact rollback only: live teleport regression.
    version = (1 if legacy else 3) if version is None else version
    templates = {1: (_LAUNCH_V1_TEMPLATE, _LAUNCH_V1_RELOCS),
                 2: (_LAUNCH_V2_TEMPLATE, _LAUNCH_V2_RELOCS),
                 3: (_LAUNCH_TEMPLATE, _LAUNCH_RELOCS),
                 4: (_LAUNCH_V4_TEMPLATE, _LAUNCH_V4_RELOCS)}
    template, relocations = templates[version]
    code = bytearray(template)
    marker = struct.pack("<I", 0x11223344)
    if code.count(marker) != 1:
        raise RuntimeError("launch state relocation mismatch")
    code[code.index(marker):code.index(marker) + 4] = struct.pack("<I", state_va)
    for offset, target in relocations.items():
        struct.pack_into("<i", code, offset, target - (code_va + offset + 4))
    return bytes(code)


def _launch_sections(pe, data):
    code = [x for x in pe.sections if x["name"] == ".afl6"]
    state = [x for x in pe.sections if x["name"] == ".afld6"]
    if not code and not state:
        sections = [x for x in pe.sections if x["name"] == ".afm5"]
        if len(sections) != 1 or sections[0]["chars"] != 0xE0000020:
            return None
        section = sections[0]
        base_va = pe.image_base + section["rva"]
        offset = _align(len(_bridge_for(base_va)), 16)
        state_offset = _align(section["raw_size"], pe.section_alignment)
        guard = _launch_guard(base_va + offset, base_va + state_offset)
        for version in (4, 3, 2, 1):
            guard = _launch_guard(base_va + offset, base_va + state_offset, version=version)
            if data[section["raw"] + offset:section["raw"] + offset + len(guard)] == guard:
                break
        if (section["vsize"] != state_offset + 1024
                or offset + len(guard) > section["raw_size"]
                or data[section["raw"] + offset:section["raw"] + offset + len(guard)] != guard
                or any(data[section["raw"] + offset + len(guard):section["raw"] + section["raw_size"]])
                or any(x["rva"] > section["rva"] for x in pe.sections)):
            raise RuntimeError("extended .afm5 launch guard validation failed")
        return base_va + offset
    if len(code) != 1 or len(state) != 1:
        raise RuntimeError("incomplete or duplicate launch sections")
    code, state = code[0], state[0]
    va, state_va = pe.image_base + code["rva"], pe.image_base + state["rva"]
    expected = _launch_guard(va, state_va)
    for version in (4, 3, 2, 1):
        expected = _launch_guard(va, state_va, version=version)
        if data[code["raw"]:code["raw"] + len(expected)] == expected:
            break
    if (code["chars"] != 0x60000020 or state["chars"] != 0xC0000040
            or code["vsize"] != len(expected) or code["raw_size"] < len(expected)
            or state["vsize"] != 1024 or state["raw_size"] < 1024
            or data[code["raw"]:code["raw"] + len(expected)] != expected
            or any(data[state["raw"]:state["raw"] + state["raw_size"]])):
        raise RuntimeError("launch guard/table validation failed")
    return va


def _launch_version(pe, data, va):
    table = next((x for x in pe.sections if x["name"] == ".afld6"), None)
    section = next(x for x in pe.sections if x["name"] == ".afm5")
    state_va = (pe.image_base + table["rva"] if table else
                pe.image_base + section["rva"] + _align(section["raw_size"], pe.section_alignment))
    raw = pe.va_to_raw(va)
    for version in (4, 3, 2, 1):
        expected = _launch_guard(va, state_va, version=version)
        if data[raw:raw + len(expected)] == expected:
            return version
    raise RuntimeError("unknown launch guard version")


def _launch_redirect(va):
    return b"\xE9" + struct.pack("<i", va - (CORRECTION_BRANCH + 5)) + b"\x90" * 3


def _validate_correction(pe: PE32, data: bytes, code_va=None) -> None:
    anchors = {
        0x008F27B7: bytes.fromhex("F3 0F 10 54 24 18  F3 0F 10 44 24 1C"),
        0x008F27EB: bytes.fromhex("85 FF 75 50"),
        0x008F2AF2: bytes.fromhex("88 9E 54 04 00 00"),
        0x008F2B0D: bytes.fromhex("C2 28 00"),
        0x01A13E84: struct.pack("<f", 3.0),
        CORRECTION_BRANCH: CORRECTION_ORIGINAL if code_va is None
        else _correction_redirect(code_va),
    }
    for va, expected in anchors.items():
        raw = pe.va_to_raw(va)
        if data[raw:raw + len(expected)] != expected:
            raise RuntimeError(f"correction anchor mismatch at 0x{va:08X}")


def _validate_build(pe: PE32, data: bytes, *, require_stock_stub: bool) -> None:
    if pe.image_base != IMAGE_BASE:
        raise RuntimeError(f"unexpected ImageBase 0x{pe.image_base:08X}")
    if any(section["name"] == ".reloc" for section in pe.sections):
        raise RuntimeError("unexpected relocation section")

    raw = pe.va_to_raw(SERVERMOVE_STUB)
    stub = data[raw:raw + 5]
    if require_stock_stub and stub != STOCK_STUB:
        raise RuntimeError(f"shared ServerMove stub mismatch: {stub.hex(' ')}")

    checks = {
        0x008EF060: bytes.fromhex("83 EC 14 83 3D A4 E9 05"),
        0x00DA3980: bytes.fromhex("6A 00"),
        0x00D9C1A0: bytes.fromhex("6A FF 68"),
        0x015E0AD0: bytes.fromhex("83 EC 10 8B 44 24"),
        0x00934DA0: bytes.fromhex("83 EC 0C 56"),
        0x00BE82E0: bytes.fromhex("83 EC 5C"),
        0x004EA100: bytes.fromhex("6A FF 68 10 CE 8B 01"),
        0x009564ED: bytes.fromhex("89 0D 38 3F 06 02 89 15 3C 3F 06 02"),
    }
    for va, expected in checks.items():
        offset = pe.va_to_raw(va)
        if data[offset:offset + len(expected)] != expected:
            raise RuntimeError(f"native anchor mismatch at 0x{va:08X}")

    # Exact WorldInfo.Pauser proof.
    proof = pe.va_to_raw(0x00A7C918)
    if data[proof] != 0xE8:
        raise RuntimeError("WorldInfo proof site is not CALL")
    disp = struct.unpack_from("<i", data, proof + 1)[0]
    if 0x00A7C918 + 5 + disp != 0x00D9C1A0:
        raise RuntimeError("WorldInfo proof CALL target changed")
    if data[proof + 5:proof + 12] != bytes.fromhex("83 B8 AC 03 00 00 00"):
        raise RuntimeError("WorldInfo.Pauser +0x3AC proof changed")

    # SetRotation wrapper proof.
    proof = pe.va_to_raw(0x00934DFD)
    if data[proof] != 0xE8:
        raise RuntimeError("SetRotation proof site is not CALL")
    disp = struct.unpack_from("<i", data, proof + 1)[0]
    if 0x00934DFD + 5 + disp != 0x00BE82E0:
        raise RuntimeError("SetRotation proof CALL target changed")

    for label, (vtable, move_impl, pwsm_impl) in KNOWN_VTABLES.items():
        if pe.u32(vtable + 0x4C8) != SERVERMOVE_STUB:
            raise RuntimeError(f"{label}: ServerMove slot changed")
        if pe.u32(vtable + 0x4CC) != CORRECTION_IMPL:
            raise RuntimeError(f"{label}: correction slot changed")
        if pe.u32(vtable + 0x4D0) != move_impl:
            raise RuntimeError(f"{label}: MoveAutonomous slot changed")
        if pe.u32(vtable + 0x528) != pwsm_impl:
            raise RuntimeError(f"{label}: PlayerWalkingServerMove slot changed")

    # PZ wrapper must still call the shared base stub.
    offset = pe.va_to_raw(PZ_DIRECT_BASE_CALL)
    if data[offset] != 0xE8:
        raise RuntimeError("PZ direct base call opcode changed")
    disp = struct.unpack_from("<i", data, offset + 1)[0]
    if PZ_DIRECT_BASE_CALL + 5 + disp != SERVERMOVE_STUB:
        raise RuntimeError("PZ direct base call target changed")

    # The supported image has 33 literal data references to the shared stripped
    # movement stub. The datetime patch does not change those dispatch tables.
    refs = data.count(struct.pack("<I", SERVERMOVE_STUB))
    if refs != 33:
        raise RuntimeError(
            f"shared ServerMove literal reference count changed: {refs} != 33"
        )


def _classify_v4(path: Path) -> dict:
    try:
        data = path.read_bytes()
        pe = PE32(data)
        if pe.image_base != IMAGE_BASE:
            raise RuntimeError(f"unexpected ImageBase 0x{pe.image_base:08X}")
        afm4 = [section for section in pe.sections if section["name"] == ".afm4"]
        stub_offset = pe.va_to_raw(SERVERMOVE_STUB)
        stub = data[stub_offset:stub_offset + 5]

        if afm4:
            if len(afm4) != 1:
                raise RuntimeError("multiple .afm4 sections")
            section = afm4[0]
            code_va = pe.image_base + section["rva"]
            if len(stub) != 5 or stub[0] != 0xE9:
                raise RuntimeError(".afm4 exists but shared stub is not JMP")
            disp = struct.unpack_from("<i", stub, 1)[0]
            if SERVERMOVE_STUB + 5 + disp != code_va:
                raise RuntimeError("shared stub does not target .afm4")
            expected = _v4_body_for(code_va)
            actual = data[section["raw"]:section["raw"] + len(expected)]
            if actual != expected:
                raise RuntimeError(
                    ".afm4 body does not match verified ServerMove-v4"
                )
            _validate_build(pe, data, require_stock_stub=False)
            return {
                "status": "already-patched",
                "path": str(path),
                "sha256": _sha(data),
                "servermove_va": f"0x{code_va:08X}",
                "message": "verified ServerMove-v4 .afm4 section is installed",
            }

        _validate_build(pe, data, require_stock_stub=True)
        return {
            "status": "unpatched-compatible",
            "path": str(path),
            "sha256": _sha(data),
            "message": "exact ServerMove-v4 native anchors and stock stub verified",
        }
    except Exception as exc:
        return {
            "status": "unsupported",
            "path": str(path),
            "message": str(exc),
        }



def classify(path: Path) -> dict:
    try:
        data = path.read_bytes()
        pe = PE32(data)
        sections = [s for s in pe.sections if s["name"] == ".afm5"]
        if not sections:
            _validate_correction(pe, data)
            result = _classify_v4(path)
            if result["status"] == "already-patched":
                result["status"] = "v4-compatible"
                result["message"] = "verified v4 input; ready for correction-ABI repair"
            return result
        if len(sections) != 1:
            raise RuntimeError("multiple .afm5 sections")
        section = sections[0]
        code_va = pe.image_base + section["rva"]
        raw = pe.va_to_raw(SERVERMOVE_STUB)
        stub = data[raw:raw + 5]
        if len(stub) != 5 or stub[0] != 0xE9:
            raise RuntimeError("v5 shared stub is not JMP")
        if SERVERMOVE_STUB + 5 + struct.unpack_from("<i", stub, 1)[0] != code_va:
            raise RuntimeError("shared stub does not target .afm5")
        expected = _bridge_for(code_va)
        if data[section["raw"]:section["raw"] + len(expected)] != expected:
            raise RuntimeError(".afm5 body does not match correction-ABI candidate")
        _validate_build(pe, data, require_stock_stub=False)
        branch_raw = pe.va_to_raw(CORRECTION_BRANCH)
        native = data[branch_raw:branch_raw + 8] == CORRECTION_ORIGINAL
        launch_va = _launch_sections(pe, data)
        launch = launch_va is not None and data[branch_raw:branch_raw + 8] == _launch_redirect(launch_va)
        if launch:
            canonical = bytearray(data)
            canonical[branch_raw:branch_raw + 8] = CORRECTION_ORIGINAL
            _validate_correction(pe, bytes(canonical))
        else:
            _validate_correction(pe, data, None if native else code_va)
        return {
            "status": "already-patched", "path": str(path),
            "sha256": _sha(data), "servermove_va": f"0x{code_va:08X}",
            "correction_policy": "launch" if launch else ("native" if native else "server"),
            "launch_guard_version": _launch_version(pe, data, launch_va) if launch_va else None,
            "message": "ServerMove-v5 correction ABI installed; gameplay verification pending",
        }
    except Exception as exc:
        return {"status": "unsupported", "path": str(path), "message": str(exc)}


def apply_patch(path: Path) -> dict:
    before = classify(path)
    if before["status"] == "already-patched":
        return before
    if before["status"] not in ("unpatched-compatible", "v4-compatible"):
        raise RuntimeError(before["message"])

    original = path.read_bytes()
    pe = PE32(original)
    new_header = pe.sec_table + pe.nsec * 40
    first_raw = min(
        (section["raw"] for section in pe.sections if section["raw"]),
        default=len(original),
    )
    if new_header + 40 > pe.size_of_headers or new_header + 40 > first_raw:
        raise RuntimeError("no free 40-byte PE section-header slot for .afm5")
    if any(original[new_header:new_header + 40]):
        raise RuntimeError("next PE section-header slot is not empty")

    last_end = max(
        section["rva"] + max(section["vsize"], section["raw_size"])
        for section in pe.sections
    )
    new_rva = _align(last_end, pe.section_alignment)
    new_raw = _align(len(original), pe.file_alignment)
    code_va = pe.image_base + new_rva
    bridge = _bridge_for(code_va)
    raw_size = _align(len(bridge), pe.file_alignment)
    new_size_image = _align(
        new_rva + len(bridge),
        pe.section_alignment,
    )

    out = bytearray(original)
    if len(out) < new_raw:
        out.extend(b"\0" * (new_raw - len(out)))
    out.extend(b"\0" * raw_size)
    out[new_raw:new_raw + len(bridge)] = bridge

    section_header = bytearray(40)
    section_header[:8] = SECTION_NAME
    struct.pack_into("<I", section_header, 8, len(bridge))
    struct.pack_into("<I", section_header, 12, new_rva)
    struct.pack_into("<I", section_header, 16, raw_size)
    struct.pack_into("<I", section_header, 20, new_raw)
    struct.pack_into("<I", section_header, 36, SECTION_CHARS)
    out[new_header:new_header + 40] = section_header

    struct.pack_into("<H", out, pe.coff + 2, pe.nsec + 1)
    struct.pack_into("<I", out, pe.opt + 4, pe.size_of_code + raw_size)
    struct.pack_into("<I", out, pe.opt + 56, new_size_image)
    struct.pack_into("<I", out, pe.opt + 64, 0)

    stub_offset = pe.va_to_raw(SERVERMOVE_STUB)
    disp = code_va - (SERVERMOVE_STUB + 5)
    out[stub_offset:stub_offset + 5] = b"\xE9" + struct.pack("<i", disp)
    correction_raw = pe.va_to_raw(CORRECTION_BRANCH)
    out[correction_raw:correction_raw + 8] = _correction_redirect(code_va)

    temporary = path.with_name(path.name + ".servermove-v5.tmp")
    backup = path.with_name(path.name + ".servermove-v5.bak")
    temporary.write_bytes(out)
    try:
        checked = classify(temporary)
        if checked["status"] != "already-patched":
            raise RuntimeError(
                "temporary ServerMove-v4 image failed read-back validation: "
                + checked["message"]
            )

        if backup.exists():
            if backup.read_bytes() != original:
                raise RuntimeError(
                    f"existing backup does not match current input: {backup}"
                )
        else:
            backup.write_bytes(original)

        os.replace(temporary, path)
        installed = classify(path)
        if installed["status"] != "already-patched":
            shutil.copy2(backup, path)
            raise RuntimeError(
                "installed ServerMove-v4 failed validation; backup restored"
            )

        installed["status"] = "patched"
        installed["backup"] = str(backup)
        return installed
    finally:
        temporary.unlink(missing_ok=True)


def install_launch_policy(path: Path) -> dict:
    before = classify(path)
    if before.get("launch_guard_version") == 4:
        raise RuntimeError("launch v4 causes teleporting; use --rollback-launch-v4 "
                           "first, or --native-correction to disable the guard")
    if before.get("correction_policy") == "launch" and before.get("launch_guard_version") == 3:
        return before
    if before["status"] != "already-patched":
        raise RuntimeError("install verified v5 first: " + before["message"])
    original = path.read_bytes()
    if _sha(original) != before["sha256"]:
        raise RuntimeError("input changed during validation")
    pe = PE32(original)
    launch_va = _launch_sections(pe, original)
    out = bytearray(original)
    if launch_va is None:
        section = next(x for x in pe.sections if x["name"] == ".afm5")
        if any(x["rva"] > section["rva"] for x in pe.sections):
            raise RuntimeError(".afm5 must be the final virtual section")
        base_va = pe.image_base + section["rva"]
        offset = _align(len(_bridge_for(base_va)), 16)
        state_offset = _align(section["raw_size"], pe.section_alignment)
        launch_va = base_va + offset
        guard = _launch_guard(launch_va, base_va + state_offset)
        if offset + len(guard) > section["raw_size"]:
            raise RuntimeError("insufficient verified .afm5 raw padding")
        if any(original[section["raw"] + offset:section["raw"] + section["raw_size"]]):
            raise RuntimeError(".afm5 launch padding is not empty")
        out[section["raw"] + offset:section["raw"] + offset + len(guard)] = guard
        # Code uses existing raw padding; state uses a zero-filled virtual tail.
        # This combined section needs write permission for the state table.
        struct.pack_into("<I", out, section["header"] + 8, state_offset + 1024)
        struct.pack_into("<I", out, section["header"] + 36, 0xE0000020)
        struct.pack_into("<I", out, pe.opt + 56,
                         _align(section["rva"] + state_offset + 1024, pe.section_alignment))
    else:
        table = next((x for x in pe.sections if x["name"] == ".afld6"), None)
        section = next(x for x in pe.sections if x["name"] == ".afm5")
        state_va = (pe.image_base + table["rva"] if table else
                    pe.image_base + section["rva"] + _align(section["raw_size"], pe.section_alignment))
        guard = _launch_guard(launch_va, state_va)
        raw = pe.va_to_raw(launch_va)
        host = next(x for x in pe.sections if x["raw"] <= raw < x["raw"] + x["raw_size"])
        if raw + len(guard) > host["raw"] + host["raw_size"]:
            raise RuntimeError("insufficient launch guard upgrade padding")
        out[raw:raw + len(guard)] = guard
        if table:
            struct.pack_into("<I", out, host["header"] + 8, len(guard))
    raw = pe.va_to_raw(CORRECTION_BRANCH)
    out[raw:raw + 8] = _launch_redirect(launch_va)
    struct.pack_into("<I", out, pe.opt + 64, 0)
    return _replace_policy_image(path, original, out, "launch")


def rollback_launch_v4(path: Path) -> dict:
    """Revert exactly v4 guard bytes to v3, preserving the active correction policy."""
    before = classify(path)
    if (before.get("status") != "already-patched"
            or before.get("launch_guard_version") != 4):
        raise RuntimeError("verified launch guard v4 required: " +
                           before.get("message", "no valid v4 guard"))
    original = path.read_bytes()
    if _sha(original) != before["sha256"]:
        raise RuntimeError("image changed since v4 validation")
    pe = PE32(original)
    launch_va = _launch_sections(pe, original)
    if launch_va is None:
        raise RuntimeError("missing verified guard")
    table = next((x for x in pe.sections if x["name"] == ".afld6"), None)
    section = next(x for x in pe.sections if x["name"] == ".afm5")
    state_va = (pe.image_base + table["rva"] if table else
                pe.image_base + section["rva"] +
                _align(section["raw_size"], pe.section_alignment))
    old_guard = _launch_guard(launch_va, state_va, version=4)
    safe_guard = _launch_guard(launch_va, state_va, version=3)
    if len(old_guard) != 240 or len(safe_guard) != 236:
        raise RuntimeError("unexpected v4/v3 guard size")
    raw = pe.va_to_raw(launch_va)
    if original[raw:raw + len(old_guard)] != old_guard:
        raise RuntimeError("v4 guard changed after validation")
    host = next(x for x in pe.sections
                if x["raw"] <= raw < x["raw"] + x["raw_size"])
    out = bytearray(original)
    out[raw:raw + len(old_guard)] = safe_guard + bytes(len(old_guard) - len(safe_guard))
    if table:
        struct.pack_into("<I", out, host["header"] + 8, len(safe_guard))
    struct.pack_into("<I", out, pe.opt + 64, 0)
    return _replace_policy_image(path, original, out, before["correction_policy"],
                                 expected_guard_version=3)


def _replace_policy_image(path, original, out, policy, expected_guard_version=None):
    temporary = path.with_name(path.name + ".correction-policy.tmp")
    backup = path.with_name(path.name + ".correction-" + _sha(original)[:16] + ".bak")
    try:
        temporary.write_bytes(out)
        checked = classify(temporary)
        if (checked.get("correction_policy") != policy or
                (expected_guard_version is not None and
                 checked.get("launch_guard_version") != expected_guard_version)):
            raise RuntimeError("policy image failed validation: " + checked["message"])
        if backup.exists():
            if backup.read_bytes() != original:
                raise RuntimeError("existing policy backup differs: " + str(backup))
        else:
            backup.write_bytes(original)
        if path.read_bytes() != original:
            raise RuntimeError("input changed before replacement")
        os.replace(temporary, path)
        installed = classify(path)
        if (installed.get("correction_policy") != policy or
                (expected_guard_version is not None and
                 installed.get("launch_guard_version") != expected_guard_version)):
            shutil.copy2(backup, path)
            raise RuntimeError("policy validation failed; backup restored")
        installed.update(status="patched", backup=str(backup))
        return installed
    finally:
        temporary.unlink(missing_ok=True)


def set_correction_policy(path: Path, policy: str) -> dict:
    """Toggle only the correction branch after validating the entire v5 image."""
    before = classify(path)
    if before["status"] != "already-patched":
        raise RuntimeError("install verified v5 first: " + before["message"])
    if before["correction_policy"] == policy:
        return before
    original = path.read_bytes()
    if _sha(original) != before["sha256"]:
        raise RuntimeError("input changed during validation")
    pe = PE32(original)
    code_va = int(before["servermove_va"], 16)
    raw = pe.va_to_raw(CORRECTION_BRANCH)
    out = bytearray(original)
    out[raw:raw + 8] = (CORRECTION_ORIGINAL if policy == "native"
                        else _correction_redirect(code_va))
    return _replace_policy_image(path, original, out, policy)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("path", type=Path, help="local TGame_AFDEV.exe")
    actions = parser.add_mutually_exclusive_group()
    actions.add_argument("--apply", action="store_true")
    actions.add_argument("--launch-correction", action="store_true",
                         help="install launch protection v3; v4 is withdrawn")
    actions.add_argument("--rollback-launch-v4", action="store_true",
                         help="revert verified v4 guard bytes to v3; does NOT re-enable disabled launch correction")
    actions.add_argument("--restore-trampoline", action="store_true",
                         help="activate verified launch guard v3 for trampoline boosts (same as --launch-correction)")
    actions.add_argument("--native-correction", action="store_true",
                         help="retain v5 ABI repair and restore native correction")
    actions.add_argument("--server-correction", action="store_true",
                         help="restore experimental v5 server correction policy")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args()

    try:
        if args.rollback_launch_v4:
            result = rollback_launch_v4(args.path)
        elif args.launch_correction or args.restore_trampoline:
            result = install_launch_policy(args.path)
        elif args.native_correction or args.server_correction:
            result = set_correction_policy(
                args.path, "native" if args.native_correction else "server")
        else:
            result = apply_patch(args.path) if args.apply else classify(args.path)
        if result.get("correction_policy") == "native":
            version = result.get("launch_guard_version")
            if version == 4:
                result["warning"] = (
                    "launch correction is INACTIVE and v4 bytes are withdrawn; "
                    "run --rollback-launch-v4, then --restore-trampoline if needed"
                )
            elif version in (1, 2, 3):
                result["warning"] = (
                    "launch correction is INACTIVE; native correction may undo "
                    "trampoline boosts. Run --restore-trampoline to activate v3 "
                    "(earlier air-control issues remain unresolved)"
                )
        code = 0 if result["status"] != "unsupported" else 1
    except Exception as exc:
        result = {
            "status": "unsupported",
            "path": str(args.path),
            "message": str(exc),
        }
        code = 1

    if args.json:
        print(json.dumps(result, sort_keys=True))
    else:
        print(f"[{result['status'].upper()}] {result.get('message', '')}")
        for key in ("path", "sha256", "servermove_va", "correction_policy", "launch_guard_version", "backup", "warning"):
            if result.get(key):
                print(f"{key}: {result[key]}")
    return code


if __name__ == "__main__":
    raise SystemExit(main())

