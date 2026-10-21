"""Build the exact PH bow-only configuration candidate from a local original."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import struct
import zlib

INPUT_SHA = "0328404749adf6273ab28e82fe25c53a465276383b4773a2a2e4c2a39892a45f"
OUTPUT_SHA = "9387d39bab57b555a047c806c9620ca5f8c827196a550256f5f6a6f5a1692564"
KEY = bytes.fromhex("5447414D451FE92C9A971A0CD1F610FB")


def build(source, destination):
    from cryptography.hazmat.primitives.ciphers import Cipher, algorithms, modes
    source, destination = Path(source), Path(destination)
    blob = source.read_bytes()
    if hashlib.sha256(blob).hexdigest() != INPUT_SHA:
        raise ValueError("Unrecognized PH configuration version")
    if destination.resolve() == source.parent.resolve():
        raise ValueError("Use a separate output directory; preserve the original")
    cipher = Cipher(algorithms.AES(KEY), modes.ECB())
    decrypt = cipher.decryptor()
    payload = decrypt.update(blob[4:]) + decrypt.finalize()
    raw = zlib.decompress(payload[4:])
    if len(raw) != struct.unpack_from("<I", payload)[0]:
        raise ValueError("Original decompressed size mismatch")
    rows = [line for line in raw.decode("gbk").splitlines()
            if line.startswith("RawItemDatas=")]
    ids = [int(re.search(r"nItemID\s*=\s*(\d+)", line)[1]) for line in rows]
    if len(rows) != 563 or len(set(ids)) != 563 or 190627 in ids:
        raise ValueError("Unexpected item table or alias collision")
    original = next(line for line in rows
                    if re.search(r"nItemID\s*=\s*100627\b", line))
    alias = re.sub(r"(nItemID\s*=\s*)100627\b",
                   lambda match: match[1] + "190627", original)
    alias, count = re.subn(r"(ConsumeType\s*=\s*)1\b",
                          lambda match: match[1] + "0", alias)
    if count != 1:
        raise ValueError("Expected one timed bow definition")
    newline = b"\r\n" if b"\r\n" in raw else b"\n"
    modified = raw + (b"" if raw.endswith((b"\n", b"\r")) else newline)
    modified += alias.encode("gbk") + newline
    payload = struct.pack("<I", len(modified)) + zlib.compress(modified)
    payload += bytes(-len(payload) % 16)
    encrypt = cipher.encryptor()
    output = blob[:4] + encrypt.update(payload) + encrypt.finalize()
    if hashlib.sha256(output).hexdigest() != OUTPUT_SHA:
        raise ValueError("Derived configuration differs from the audited candidate")
    manifest = dict(version=1, aliases={"100627": 190627},
                    input_config_sha256=INPUT_SHA, client_config_sha256=OUTPUT_SHA,
                    scope="bow-only experimental; requires matching client config")
    destination.mkdir(parents=True, exist_ok=True)
    for name in ("DefaultItemLibrary.ini", "permanent_item_aliases.json"):
        if (destination / name).exists():
            raise FileExistsError(destination / name)
    (destination / "DefaultItemLibrary.ini").write_bytes(output)
    (destination / "permanent_item_aliases.json").write_text(
        json.dumps(manifest, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("original")
    parser.add_argument("output_directory")
    args = parser.parse_args()
    build(args.original, args.output_directory)
