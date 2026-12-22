"""Optional setting: send selected rooms to an already running Linux dedicated server.

Off by default. When a room's map is listed in ``maps``, StartMatch gives the client the Linux server's address and no
AFDEV process or UDP bridge is started on this PC. All other maps keep the normal AFDEV spawner.

The Linux server must be started first, with the same map, and must use the DSKey that this emulator sends in A11A.
"""
from __future__ import annotations

from dataclasses import dataclass
import ipaddress
import json
import os
from pathlib import Path
from typing import FrozenSet, Mapping, Optional

CONFIG_FILE = Path(__file__).resolve().parents[1] / "config" / "linux_dedicated_server.json"
FIELDS = {"enabled", "host", "port", "maps"}


@dataclass(frozen=True)
class LinuxDedicatedServer:
    host: str
    port: int
    maps: FrozenSet[str]  # lower case package names

    def serves(self, map_name: str) -> bool:
        return str(map_name or "").strip().casefold() in self.maps


def load(environ: Optional[Mapping[str, str]] = None, path: Optional[Path] = None) -> Optional[LinuxDedicatedServer]:
    """Read config/linux_dedicated_server.json; AF_LINUX_DS_* variables override it. None means off."""
    env = os.environ if environ is None else environ
    path = Path(env.get("AF_LINUX_DS_CONFIG") or path or CONFIG_FILE)
    data: dict = {}
    if path.is_file():
        try:
            data = json.loads(path.read_text(encoding="utf-8-sig"))
        except ValueError as exc:
            raise ValueError(f"{path.name} is not valid JSON: {exc}") from None
        if not isinstance(data, dict) or set(data) - FIELDS:
            raise ValueError(f"{path.name}: allowed keys are {', '.join(sorted(FIELDS))}")

    enabled = data.get("enabled", False)
    if not isinstance(enabled, bool):
        raise ValueError("linux_dedicated_server: enabled must be true or false")
    if env.get("AF_LINUX_DS_ENABLED", "").strip():
        enabled = env["AF_LINUX_DS_ENABLED"].strip().lower() not in ("0", "false", "off", "no")
    if not enabled:
        return None

    try:
        host = str(ipaddress.IPv4Address(str(env.get("AF_LINUX_DS_HOST") or data.get("host") or "").strip()))
    except ValueError:
        raise ValueError("linux_dedicated_server: host must be an IPv4 address that the game client can reach") from None
    try:
        port = int(env.get("AF_LINUX_DS_PORT") or data.get("port") or 7777)
    except (TypeError, ValueError):
        port = 0
    if not 1 <= port <= 65535:
        raise ValueError("linux_dedicated_server: port must be 1..65535")
    maps = data.get("maps", [])
    if env.get("AF_LINUX_DS_MAPS", "").strip():
        maps = env["AF_LINUX_DS_MAPS"].split(",")
    if not isinstance(maps, list) or not all(isinstance(name, str) for name in maps):
        raise ValueError("linux_dedicated_server: maps must be a list of map names")
    names = frozenset(name.strip().casefold() for name in maps if name.strip())
    if not names:
        raise ValueError("linux_dedicated_server: list the map the Linux server is running in maps")
    return LinuxDedicatedServer(host, port, names)
