import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from server.assaultfire_ds_spawner import DSCapacityError, DedicatedServerSpawner, SpawnerConfig
from server.linux_dedicated_server import LinuxDedicatedServer, load

BIO = "Bio-Factory_22_Main"
ON = {"AF_LINUX_DS_ENABLED": "1", "AF_LINUX_DS_HOST": "192.0.2.10", "AF_LINUX_DS_MAPS": BIO}


class SettingsTests(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.path = Path(self.dir.name) / "linux_dedicated_server.json"

    def write(self, **values):
        self.path.write_text(json.dumps(values), encoding="utf-8")

    def test_off_without_file_and_when_disabled(self):
        self.assertIsNone(load({}, self.path))
        self.write(enabled=False, host="", maps=[])
        self.assertIsNone(load({}, self.path))

    def test_file_and_environment_override(self):
        self.write(enabled=True, host="192.0.2.10", port=7778, maps=[BIO])
        found = load({}, self.path)
        self.assertEqual((found.host, found.port), ("192.0.2.10", 7778))
        self.assertTrue(found.serves("bio-factory_22_main"))
        self.assertFalse(found.serves("SV-Maya_3_Main"))
        self.assertEqual(load({"AF_LINUX_DS_PORT": "9000"}, self.path).port, 9000)
        self.assertIsNone(load({"AF_LINUX_DS_ENABLED": "0"}, self.path))

    def test_invalid_settings_are_rejected(self):
        for bad in ({"AF_LINUX_DS_HOST": "example"}, {"AF_LINUX_DS_PORT": "70000"}, {"AF_LINUX_DS_MAPS": " , "}):
            with self.subTest(bad), self.assertRaises(ValueError):
                load({**ON, **bad}, self.path)
        self.write(enabled=True, hosts="192.0.2.10")
        with self.assertRaises(ValueError):
            load({}, self.path)

    def test_example_file_is_valid_and_off(self):
        self.assertIsNone(load({}, Path(__file__).resolve().parents[1] / "config" / "linux_dedicated_server.example.json"))


class RoutingTests(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.spawner = DedicatedServerSpawner(SpawnerConfig(
            create_cooldown=0, runtime_dir=Path(self.dir.name),
            linux_server=LinuxDedicatedServer("192.0.2.10", 7777, frozenset({BIO.casefold()}))))
        self.addCleanup(self.spawner.shutdown_all)
        for target in (patch.object(DedicatedServerSpawner, "_udp_port_available", return_value=True),
                       patch("server.assaultfire_ds_spawner.subprocess.Popen", side_effect=AssertionError("started a process"))):
            target.start()
            self.addCleanup(target.stop)

    def room(self, owner):
        # MapId 74 is Bio-Factory_22_Main in the stock catalog; 516 is the Mutation mode.
        return self.spawner.reserve_lobby(owner_id=owner, mode_id=516, map_id=74, map_name=BIO)

    def test_listed_map_uses_linux_server_without_a_process(self):
        room = self.spawner.arm_lobby(self.room(1).room_id)
        self.assertEqual((room.map_name, room.game_class), (BIO, "TGBioGame.TGBioMatch"))
        self.assertEqual((room.public_host, room.public_port, room.state), ("192.0.2.10", 7777, "READY"))
        self.assertIs(self.spawner.arm_lobby(room.room_id), room)

    def test_second_room_waits_until_the_first_round_ends(self):
        first, second = self.room(1), self.room(2)
        self.spawner.arm_lobby(first.room_id)
        with self.assertRaises(DSCapacityError):
            self.spawner.arm_lobby(second.room_id)
        with patch.object(DedicatedServerSpawner, "_kill_pid", side_effect=AssertionError("killed a process")):
            self.spawner.end_round(first.room_id)
        self.assertTrue(self.spawner.arm_lobby(second.room_id).linux_remote)

    def test_other_maps_keep_the_normal_spawner(self):
        room = self.spawner.reserve_lobby(owner_id=3, mode_id=0x2001, map_id=0x2F, map_name="SV-Maya_3_Main")
        with self.assertRaises(Exception) as caught:
            self.spawner.arm_lobby(room.room_id)
        self.assertFalse(room.linux_remote)
        self.assertNotIsInstance(caught.exception, DSCapacityError)


if __name__ == "__main__":
    unittest.main()
