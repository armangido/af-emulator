"""Reversible, exact-version PH permanent inventory display patch. Python 3.12."""
import argparse
import base64
import hashlib
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import zlib

ORIGINAL = "b418d11744774155c3961668615921038b92e6e6700245285ced4b5b22fcbc5b"
PATCHED = "a92d4abcbcce8d783d531b3ff2c33f9bbcd139c891f30362e314d267c375abf9"
OUTPUT_SIZE = 3907378


def digest(data):
    return hashlib.sha256(data).hexdigest()


def transform(source, delta):
    if digest(source) != ORIGINAL:
        raise ValueError("This file is a different version. Nothing was changed.")
    data = zlib.decompress(base64.b85decode(delta.strip()))
    result = bytearray()
    pos = 0
    while pos < len(data):
        op = data[pos:pos + 1]
        pos += 1
        if op == b"C":
            offset, count = struct.unpack_from("<II", data, pos)
            pos += 8
            if offset + count > len(source):
                raise ValueError("Invalid copy range.")
            result.extend(source[offset:offset + count])
        elif op == b"L":
            count, = struct.unpack_from("<I", data, pos)
            pos += 4
            if pos + count > len(data):
                raise ValueError("Invalid patch literal.")
            result.extend(data[pos:pos + count])
            pos += count
        else:
            raise ValueError("Invalid patch operation.")
        if len(result) > OUTPUT_SIZE:
            raise ValueError("Invalid patch size.")
    if len(result) != OUTPUT_SIZE or digest(result) != PATCHED:
        raise ValueError("Patch integrity check failed. Nothing was changed.")
    return bytes(result)


def replace_atomic(path, data):
    fd, name = tempfile.mkstemp(prefix=path.name + ".", suffix=".tmp", dir=path.parent)
    try:
        with os.fdopen(fd, "wb") as stream:
            stream.write(data)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(name, path)
    finally:
        Path(name).unlink(missing_ok=True)


def install(path, restore=False):
    path = Path(path).resolve(strict=True)
    if not path.is_file():
        raise ValueError("Choose the installed TGameGfxUI.u file.")
    source = path.read_bytes()
    current = digest(source)
    backup = path.with_name(path.name + ".before-permanent-ui.bak")
    if restore:
        if current == ORIGINAL:
            print("Original file already installed.")
            return
        if current != PATCHED:
            raise ValueError("Current file is neither the original nor this patch. Nothing changed.")
        saved = backup.read_bytes()
        if digest(saved) != ORIGINAL:
            raise ValueError("Backup integrity check failed. Nothing changed.")
        replace_atomic(path, saved)
        print("Original UI restored.")
        return
    if current == PATCHED:
        print("Permanent UI patch already installed.")
        return
    result = transform(source, Path(__file__).with_name("patch.b85").read_bytes())
    if backup.exists():
        if digest(backup.read_bytes()) != ORIGINAL:
            raise ValueError("An unrelated backup exists. Nothing changed.")
    else:
        with backup.open("xb") as stream:
            stream.write(source)
            stream.flush()
            os.fsync(stream.fileno())
    replace_atomic(path, result)
    print("Permanent UI patch installed successfully.")
    print("Backup: " + str(backup))
    print("Relaunch the game and inspect existing permanent items and one rental.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("file", nargs="?", help="Installed PH TGameGfxUI.u")
    parser.add_argument("--restore", action="store_true")
    args = parser.parse_args()
    try:
        if os.name == "nt":
            listing = subprocess.run(
                ["tasklist", "/FI", "IMAGENAME eq TGame.exe", "/FO", "CSV", "/NH"],
                capture_output=True, text=True, check=True)
            if any(line.lower().startswith('"tgame.exe"') for line in listing.stdout.splitlines()):
                raise ValueError("Close TGame.exe before changing the UI package.")
        if args.file is None:
            import tkinter as tk
            from tkinter import filedialog
            root = tk.Tk()
            root.withdraw()
            args.file = filedialog.askopenfilename(
                title="Select the installed PH TGameGfxUI.u",
                filetypes=[("PH UI package", "TGameGfxUI.u"), ("All files", "*")])
            root.destroy()
            if not args.file:
                print("Cancelled. Nothing changed.")
                return 0
        install(args.file, args.restore)
        return 0
    except (OSError, ValueError, struct.error, zlib.error, subprocess.SubprocessError) as error:
        print("ERROR:", error)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
