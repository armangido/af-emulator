"""PH proto_ds2dsm.tdr (TDR v8) input for gen_tdr_structs.py.

Run from rust/ with python3 tools/gen_tdr_structs.py PATH/proto_ds2dsm.tdr \
    crates/af-proto/src/ds2dsm.rs DS2DSM
The root selects a body by Head.Cmd, not by a sibling scalar like v11 ChatPkg.
Emit the head and each tagged message separately. MaxBody is union storage.
"""
import struct

BASE = 0xa4
HEADER = 0xbc
FIELD = 0xc0


class Dsm:
    def __init__(self, data):
        self.data = data
        self.macros = {}
        self.names = {}
        self.headers = {}
        for i in range(self.word(0x2c)):
            pos = BASE + 72 * i
            self.macros[self.name(pos, 64)] = self.word(pos + 64)
        for i in range(self.word(0x24)):
            offset = self.word(BASE + self.word(0x54) + 8 * i)
            pos = BASE + offset
            assert self.word(pos + 48) == offset
            name = self.name(pos + 120)
            self.names[offset] = name
            self.headers[name] = pos

    def word(self, pos):
        return struct.unpack_from('<I', self.data, pos)[0]

    def name(self, pos, size=32):
        return self.data[pos:pos+size].split(b'\0')[0].decode('ascii')

    def fields(self, name):
        pos = self.headers[name]
        fields = []
        for i in range(self.word(pos + 44)):
            start = pos + HEADER + FIELD * i
            f = struct.unpack_from('<34I', self.data, start)
            ref = self.name(BASE + f[23] + 136) if f[8] > 1 and f[23] != 0xffffffff else None
            fields.append(dict(name=self.name(start + 136), ty=f[2], el=f[6], strcap=f[7],
                               cap=f[8], refer=ref, nested=self.names.get(f[29]), case=f[0], macro=f[11]))
        return self.word(pos + 24), fields

    def messages(self):
        root = self.headers['DSDSMPkg']
        selector = self.word(root + HEADER + FIELD + 26 * 4)
        assert self.name(BASE + selector + 136) == 'Cmd'
        result = {}
        for arm in self.fields('DSDSMPkgBody')[1]:
            if arm['name'] == 'MaxBody':
                continue
            macro = list(self.macros)[arm["macro"]]
            assert macro.startswith('ID_') and self.macros[macro] == arm['case']
            result[arm['nested']] = macro
        return result
