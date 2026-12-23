"""Read-only reader for the PH TGame/TDR/*.tdr (v11, 32-bit) metalibs.

Pointer base 0x114; struct header 0xB8 bytes (46 u32); field record 0xB4 (45 u32). Field words:
2 type id, 3 name, 6 element size, 8 string capacity, 9 array capacity, 10 offset, 24 refer-count
field record, 30 nested struct header (same geometry as rust/crates/af-tdr/src/metalib.rs).
"""
import hashlib
import struct

B = 0x114
SH = 0xB8
FS = 0xB4
NONE = 0xFFFFFFFF


class Lib:
    def __init__(self, path):
        self.d = open(path, 'rb').read()
        self.sha256 = hashlib.sha256(self.d).hexdigest()
        self.structs = {}
        self.by_off = {}
        d = self.d
        o = 0
        end = len(d) - B - SH
        while o < end:
            if struct.unpack_from('<I', d, B + o + 60)[0] == o:
                h = struct.unpack_from('<46I', d, B + o)
                n = h[0]
                if 0 < n < 1024 and h[33] < len(d) - B:
                    try:
                        name = self.text(h[33])
                    except Exception:
                        name = None
                    if name and name.isidentifier():
                        self.by_off[o] = name
                        self.structs[name] = (o, h)
            o += 4

    def text(self, p):
        o = B + p
        return self.d[o:self.d.index(b'\0', o)].decode('gbk')
