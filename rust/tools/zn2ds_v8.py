"""PH proto_zn2ds.tdr v8 input for gen_tdr_structs. Unlike v11, names are inline.
The two extents in v8 are packed (strings occupy one byte) and in-memory.
Use the former for Spec offsets, as in the v11 verifier.
"""
import struct


class Library:
    def __init__(self, data):
        self.data = data
        assert data[:4] == b'\xd6\x02\x08\0'
        self.macros = {}
        for i in range(self.words(0x2c, 1)[0]):
            p = 164 + 72*i
            self.macros[self.name(p)] = struct.unpack_from('<i', data, p+64)[0]
        self.by_off = {}
        for i in range(self.words(0x24, 1)[0]):
            off, length = self.words(164 + self.words(0x54, 1)[0] + i*8, 2)
            h = self.words(164 + off, 30)
            assert h[12] == off and length >= 188 + 192*h[11]
            self.by_off[off] = self.name(164 + off + 120)

    def words(self, p, n):
        return struct.unpack_from(f'<{n}I', self.data, p)

    def name(self, p):
        return self.data[p:p+64].split(b'\0')[0].decode('ascii')

    def fields(self, name):
        off = next(o for o, n in self.by_off.items() if n == name)
        h = self.words(164 + off, 30)
        names = {p: self.name(164 + p + 136)
                 for p in range(off+188, off+188+192*h[11], 192)}
        fields = []
        for p, field in names.items():
            f = self.words(164 + p, 34)
            ref = names[f[23]] if f[8] > 1 and f[23] != 0xffffffff else None
            fields.append(dict(name=field, ty=f[2], el=f[5], strcap=f[7] if f[2] == 21 else 0,
                               cap=f[8], refer=ref, nested=self.by_off.get(f[29]), select=None, case=f[0]))
        return h[6], fields
