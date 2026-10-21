"""Install or restore the bow-only item configuration candidate. Python 3.12."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import tempfile


def sha(data):
    return hashlib.sha256(data).hexdigest()


def atomic(path, data):
    fd, temporary = tempfile.mkstemp(dir=path.parent, prefix=path.name + ".")
    try:
        with os.fdopen(fd, "wb") as stream:
            stream.write(data)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temporary, path)
    finally:
        Path(temporary).unlink(missing_ok=True)


def apply(config, server, restore=False):
    root = Path(__file__).resolve().parent
    payload = (root / "DefaultItemLibrary.ini").read_bytes()
    mapping = (root / "permanent_item_aliases.json").read_bytes()
    spec = json.loads(mapping)
    before, after = spec["input_config_sha256"], spec["client_config_sha256"]
    if sha(payload) != after:
        raise ValueError("Candidate configuration failed its hash check.")
    config, server = Path(config).resolve(strict=True), Path(server).resolve(strict=True)
    target = server.parent / "permanent_item_aliases.json"
    backup = config.with_name(config.name + ".before-bow-config.bak")
    current = config.read_bytes()
    if sha(current) not in (before, after):
        raise ValueError("Installed config is a different version. Nothing changed.")
    if target.exists() and target.read_bytes() != mapping:
        raise ValueError("An unrelated alias mapping exists. Nothing changed.")
    if restore:
        saved = backup.read_bytes() if sha(current) == after else current
        if sha(saved) != before:
            raise ValueError("Original backup failed its hash check.")
        atomic(config, saved)
        target.unlink(missing_ok=True)
        print("Original configuration restored; bow alias disabled.")
        return
    if "_ph_load_permanent_item_aliases" not in server.read_text(encoding="utf-8"):
        raise ValueError("Update to the config candidate server branch first.")
    if backup.exists() and sha(backup.read_bytes()) != before:
        raise ValueError("An unrelated backup exists. Nothing changed.")
    if sha(current) == before and not backup.exists():
        with backup.open("xb") as stream:
            stream.write(current)
    if not backup.exists() or sha(backup.read_bytes()) != before:
        raise ValueError("A verified original backup is required.")
    had_mapping = target.exists()
    try:
        atomic(config, payload)
        atomic(target, mapping)
    except OSError:
        atomic(config, current)
        if not had_mapping:
            target.unlink(missing_ok=True)
        raise
    print("Bow configuration candidate installed. Restart server and client.")
    print("No TGameGfxUI.u was changed. Check your existing bow; no purchase needed.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("config", nargs="?")
    parser.add_argument("server", nargs="?")
    parser.add_argument("--restore", action="store_true")
    args = parser.parse_args()
    try:
        if not args.config or not args.server:
            import tkinter as tk
            from tkinter import filedialog
            root = tk.Tk()
            root.withdraw()
            args.config = args.config or filedialog.askopenfilename(
                title="Select INSTALLED PH Config/DefaultItemLibrary.ini",
                filetypes=[("Item configuration", "DefaultItemLibrary.ini")])
            if args.config:
                args.server = args.server or filedialog.askopenfilename(
                    title="Select candidate server/assaultfire_server_v143b.py",
                    filetypes=[("AF server", "assaultfire_server_v143b.py")])
            root.destroy()
        if not args.config or not args.server:
            print("Cancelled. Nothing changed.")
            return 0
        apply(args.config, args.server, args.restore)
        return 0
    except (OSError, ValueError) as error:
        print("ERROR:", error)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
