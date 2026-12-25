"""Generate Rust TdrStruct code from a PH metalib.

    python3 gen_tdr_structs.py proto_c2zn.tdr OUT.rs PREFIX [--extern NAME=rust::path ...] [--message NAME=ID_MACRO ...] STRUCT...

Emits each named struct and every struct it nests, with field order, TDR types, capacities and
refer links exactly as compiled, an `impl Message` for structs whose name matches an `ID_` macro,
and `<PREFIX>_SPECS` / `<PREFIX>_MACROS` for `af_proto::verify`. `--extern` reuses a struct that
already exists elsewhere in af-proto instead of emitting it again. Use `--message` when a
C2ZNPkgBody member uses a differently named ID macro.
"""
import os, re, struct, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import tdrlib
from tdrlib import B, SH, FS, NONE

LIB, OUT, PREFIX = sys.argv[1], sys.argv[2], sys.argv[3]
WANT, EXTERN, MESSAGE = [], {}, {}
_args = sys.argv[4:]
while _args:
    a = _args.pop(0)
    if a == '--extern':
        k, v = _args.pop(0).split('=', 1); EXTERN[k] = v
    elif a == '--message':
        k, v = _args.pop(0).split('=', 1); MESSAGE[k] = v
    else:
        WANT.append(a)
with open(LIB, 'rb') as source:
    d = source.read(0x91)
dsm = None
if d[:4] == bytes.fromhex('d6020800') and d[0x84:0x91] == b'proto_ds2dsm\0':
    from ds2dsm import Dsm
    with open(LIB, "rb") as source:
        dsm = Dsm(source.read())
    MESSAGE.update(dsm.messages())
    WANT = ['DSDSMPkgHead', *MESSAGE]
else:
    L = tdrlib.Lib(LIB); d = L.d

def txt(p):
    if p in (0, NONE) or p >= len(d) - B: return None
    o = B + p; return d[o:d.index(b'\0', o)].decode('gbk', 'replace')

v8 = None
if not dsm and d[:4] == b'\xd6\x02\x08\0':
    import zn2ds_v8
    v8 = zn2ds_v8.Library(d)
ms = dsm.macros if dsm else (v8.macros if v8 else {})
i = 0
while not dsm and not v8:
    np, val, a, b = struct.unpack_from('<IiII', d, B + i * 16)
    n = txt(np)
    if not n or not n.replace('_', 'a').isalnum(): break
    ms[n] = val; i += 1
id_by_key = {}
for n, v in ms.items():
    if n.startswith('ID_'):
        id_by_key[n[3:].replace('_', '').upper()] = (n, v & 0xffffffff)

SCALAR = {2: ('i8', 'i8', 1), 3: ('u8', 'u8', 1), 24: ('u8', 'u8', 1), 5: ('i16', 'i16', 2), 6: ('u16', 'u16', 2),
          7: ('i32', 'i32', 4), 8: ('u32', 'u32', 4), 11: ('i64', 'i64', 8), 12: ('u64', 'u64', 8), 19: ('u32', 'u32', 4)}
TYNAME = {0: 'UNION', 1: 'STRUCT', 2: 'I8', 3: 'U8', 24: 'U8', 5: 'I16', 6: 'U16', 7: 'I32', 8: 'U32', 11: 'I64', 12: 'U64', 15: 'DATETIME', 19: 'IP', 21: 'STRING'}
RUST_KW = {'type', 'match', 'ref', 'move', 'self', 'loop', 'mod', 'fn', 'impl', 'use', 'as', 'box', 'in', 'where', 'static', 'const', 'struct', 'enum', 'trait', 'crate', 'super', 'final', 'override', 'priv', 'abstract', 'yield', 'do', 'try', 'async', 'await', 'dyn', 'macro', 'virtual', 'unsized', 'become', 'typeof'}

def snake(n):
    s = re.sub(r'([a-z0-9])([A-Z])', r'\1_\2', n)
    s = re.sub(r'([A-Z]+)([A-Z][a-z])', r'\1_\2', s).lower()
    if s in RUST_KW: s += '_'
    if s[0].isdigit(): s = 'f_' + s
    return s

def fields(name):
    if dsm: return dsm.fields(name)
    if v8: return v8.fields(name)
    o, h = L.structs[name]; n = h[11]
    recs = {}; fs = []
    for k in range(n):
        at = o + SH + k * FS; f = struct.unpack_from('<45I', d, B + at); recs[at] = txt(f[3]); fs.append(f)
    out = []
    for f in fs:
        ref = recs.get(f[24]) if f[9] > 1 and f[24] != NONE else None
        nest = L.by_off.get(f[30]) if f[2] in (0, 1) else None
        # PH ChatPkg.ChatInfo points at ChatInfoType (record word 27). ChatInfo's
        # overlapping arm records carry their selector values in word 0.
        select = recs.get(f[27]) if f[2] == 0 else None
        out.append(dict(name=txt(f[3]), ty=f[2], el=f[6], strcap=f[8] if f[2] == 21 else 0,
                        cap=f[9], refer=ref, nested=nest, select=select, case=f[0]))
    return h[6], out

# Keep IEEE-754 coefficient bits intact, including NaNs, under Eq.
SCALAR[17] = ('u32', 'u32', 4)
TYNAME[17] = 'FLOAT'
order = []; seen = set(); unions = {}
def visit(n):
    if n in seen or n in EXTERN: return
    seen.add(n)
    _, fs = fields(n)
    for f in fs:
        if f['ty'] not in SCALAR and f['ty'] not in (0, 1, 15, 21):
            raise SystemExit(f'{n}.{f["name"]}: unsupported type {f["ty"]}')
        if f['ty'] == 0 and f['nested'] not in EXTERN:
            selector = next((field for field in fs if field['name'] == f['select']), None)
            if not selector or selector['ty'] not in (6, 7) or f['cap'] != 1:
                raise SystemExit(f'{n}.{f["name"]}: expected a scalar union selected by a u16 or i32')
            tag_type = SCALAR[selector['ty']][0]
            if unions.setdefault(f['nested'], tag_type) != tag_type:
                raise SystemExit(f'{n}: inconsistent union selector types')
        if f['nested']: visit(f['nested'])
    order.append(n)
for n in WANT: visit(n)

def rtype(f):
    t = f['ty']
    if t in SCALAR: base = SCALAR[t][0]
    elif t == 15: base = 'TdrDateTime'
    elif t == 21: base = 'String'
    else: base = EXTERN.get(f['nested'], f['nested'])
    return f'Vec<{base}>' if f['cap'] > 1 else base

def enc_one(f, expr):
    t = f['ty']
    if t in SCALAR: return f'w.{SCALAR[t][1]}({expr});'
    if t == 15: return f'w.bytes(&{expr}.to_wire());'
    if t == 21: return f'w.string(&{expr}, {f["strcap"]})?;'
    return f'{expr}.encode(w)?;'

def dec_one(f):
    t = f['ty']
    if t in SCALAR: return f'r.{SCALAR[t][1]}()?'
    if t == 15: return 'TdrDateTime::from_wire(r.bytes(8)?.try_into().expect("8 bytes"))'
    if t == 21: return f'r.string({f["strcap"]})?'
    return f'{EXTERN.get(f["nested"], f["nested"])}::decode(r)?'

def default_of(f):
    t = f['ty']
    if t in SCALAR: return '0'
    if t == 15: return 'TdrDateTime::default()'
    if t == 21: return 'String::new()'
    return f'{EXTERN.get(f["nested"], f["nested"])}::default()'

def lit(f):
    r = f'Some("{f["refer"]}")' if f['refer'] else 'None'
    nn = f'Some("{f["nested"]}")' if f['nested'] else 'None'
    return (f'FieldSpec {{ name: "{f["name"]}", type_id: {TYNAME[f["ty"]]}, element_size: {f["el"]}, capacity: {f["cap"]}, '
            f'string_capacity: {f["strcap"]}, refer: {r}, nested: {nn} }}')

out = [f'// @generated by gen_tdr_structs.py from PH TGame/TDR/{os.path.basename(LIB)}. Do not edit by hand.\n']
if dsm:
    out = ['// @generated from PH proto_ds2dsm.tdr by gen_tdr_structs.py (see tools/ds2dsm.py).',
           '#![allow(non_camel_case_types, clippy::all)]',
           'use crate::{FieldSpec, Message, Spec, TdrStruct, count_of};',
           'use af_tdr::metalib::ty::*;', 'use af_tdr::{Reader, Result, TdrError, Writer};', '']
    extra = [k for k in ms if k.startswith(('_DS_STATE_', 'CONTROL_CMD_')) or
             k in ('PROTOCOL_MAGIC', 'MAX_DSM_FORWARDING_LEN', '_ERROR_NO_ERROR')]
    for k in extra:
        out.append(f'pub const {k}: i32 = {ms[k]};')
    out.append('')
msgs = []
selectors = []
def emit_union(n, native, fs):
    tag_type = unions[n]
    max_tag = 0xffff if tag_type == 'u16' else 0x7fffffff
    if any(f['ty'] != 1 or f['cap'] != 1 or f['case'] > max_tag for f in fs):
        raise SystemExit(f'{n}: expected scalar struct arms with valid selectors')
    out.append(f'#[derive(Debug, Clone, PartialEq, Eq)]\npub enum {n} {{')
    for f in fs:
        out.append(f'    {f["name"]}({rtype(f)}),')
    out.append('}\n')
    out.append(f'impl Default for {n} {{')
    out.append(f'    fn default() -> Self {{ Self::{fs[0]["name"]}(Default::default()) }}')
    out.append('}\n')
    out.append(f'impl {n} {{')
    out.append(f'    const SPEC: Spec = Spec {{ name: "{n}", native_size: {native}, fields: &[')
    for f in fs:
        out.append(f'        {lit(f)},')
    out.append('    ] };')
    out.append('    fn tag(&self) -> ' + tag_type + ' {\n        match self {')
    for f in fs:
        out.append(f'            Self::{f["name"]}(_) => {f["case"]},')
    out.append('        }\n    }')
    out.append('    fn encode(&self, w: &mut Writer) -> Result<()> {\n        match self {')
    for f in fs:
        out.append(f'            Self::{f["name"]}(v) => v.encode(w),')
    out.append('        }\n    }')
    out.append("    fn decode(tag: " + tag_type + ", r: &mut Reader<'_>) -> Result<Self> {\n        match tag {")
    for f in fs:
        out.append(f'            {f["case"]} => Ok(Self::{f["name"]}({dec_one(f)})),')
    out.append(f'            _ => Err(TdrError::Invalid {{ field: "{n}", detail: format!("unknown union selector {{tag}}") }}),')
    out.append('        }\n    }\n}\n')

for n in order:
    native, fs = fields(n)
    if n in unions:
        emit_union(n, native, fs)
        continue
    names = [snake(f['name']) for f in fs]
    union_defaults = {
        f['select']: (0 if f['nested'] in EXTERN else fields(f['nested'])[1][0]['case']) for f in fs if f['ty'] == 0
    }
    traits = 'Debug, Clone, PartialEq, Eq' if union_defaults else 'Debug, Clone, PartialEq, Eq, Default'
    out.append(f'#[derive({traits})]\npub struct {n} {{')
    for f, fn in zip(fs, names):
        out.append(f'    pub {fn}: {rtype(f)},')
    out.append('}\n')
    if union_defaults:
        out.append(f'impl Default for {n} {{')
        out.append('    fn default() -> Self {')
        out.append('        Self {')
        for f, fn in zip(fs, names):
            value = union_defaults.get(f['name'], 'Default::default()')
            out.append(f'            {fn}: {value},')
        out.append('        }\n    }\n}\n')
    out.append(f'impl TdrStruct for {n} {{')
    out.append(f'    const SPEC: Spec = Spec {{ name: "{n}", native_size: {native}, fields: &[')
    for f in fs: out.append(f'        {lit(f)},')
    out.append('    ] };')
    out.append('    fn encode(&self, w: &mut Writer) -> Result<()> {')
    for f, fn in zip(fs, names):
        if f['cap'] > 1:
            cap = f['cap']
            if f['refer']:
                out.append(f'        let n = count_of(i64::from(self.{snake(f["refer"])}), "{f["name"]}", {cap})?;')
            else:
                out.append(f'        let n = {cap};')
            out.append(f'        if self.{fn}.len() > {cap} {{ return Err(TdrError::ArrayTooLong {{ field: "{f["name"]}", count: self.{fn}.len(), cap: {cap} }}); }}')
            out.append(f'        for i in 0..n {{ match self.{fn}.get(i) {{ Some(v) => {{ {enc_one(f, "*v" if f["ty"] in SCALAR else "v")} }} None => {{ let v = {default_of(f)}; {enc_one(f, "v")} }} }} }}')
        elif f['ty'] == 0:
            if f['nested'] in EXTERN:
                out.append(f'        self.{fn}.encode_selected(self.{snake(f["select"])}, w)?;')
                continue
            selectors.append((n, f['name'], f['select']))
            out.append(f'        if self.{snake(f["select"])} != self.{fn}.tag() {{')
            out.append(f'            return Err(TdrError::Invalid {{ field: "{f["name"]}", detail: "selector does not match union arm".into() }});')
            out.append('        }')
            out.append(f'        {enc_one(f, "self." + fn)}')
        else:
            out.append(f'        {enc_one(f, "self." + fn)}')
    out.append('        Ok(())\n    }')
    out.append("    fn decode(r: &mut Reader<'_>) -> Result<Self> {")
    for f, fn in zip(fs, names):
        if f['cap'] > 1:
            cap = f['cap']
            if f['refer']:
                out.append(f'        let n = r.count("{f["name"]}", usize::try_from(i64::from({snake(f["refer"])})).unwrap_or(usize::MAX), {cap})?;')
            else:
                out.append(f'        let n = {cap};')
            out.append(f'        let {fn} = (0..n).map(|_| Ok({dec_one(f)})).collect::<Result<Vec<_>>>()?;')
        elif f['ty'] == 0:
            method = "decode_selected" if f['nested'] in EXTERN else "decode"
            out.append(f'        let {fn} = {rtype(f)}::{method}({snake(f["select"])}, r)?;')
        else:
            out.append(f'        let {fn} = {dec_one(f)};')
    out.append(f'        Ok(Self {{ {", ".join(names)} }})\n    }}\n}}\n')
    key = n.replace('_', '').upper()
    if n in MESSAGE or key in id_by_key:
        mac, v = (MESSAGE[n], ms[MESSAGE[n]]) if n in MESSAGE else id_by_key[key]
        out.append(f"impl Message for {n} {{ const CMD: u16 = {v:#06x}; const CMD_MACRO: &'static str = \"{mac}\"; }}\n")
        msgs.append((mac, v))
out.append(f'pub const {PREFIX}_SPECS: &[Spec] = &[')
for n in order: out.append(f'    {n}::SPEC,')
out.append('];\n')
out.append(f'pub const {PREFIX}_MACROS: &[(&str, i32)] = &[')
for mac, v in msgs: out.append(f'    ("{mac}", {v:#06x}),')
if dsm:
    for mac in extra: out.append(f'    ("{mac}", {mac}),')
out.append('];')
if unions:
    out.append(f'\npub const {PREFIX}_UNIONS: &[(&str, &[u32])] = &[')
    for n in order:
        if n in unions:
            tags = ', '.join(str(f['case']) for f in fields(n)[1])
            out.append(f'    ("{n}", &[{tags}]),')
    out.append('];')
    out.append(f'\npub const {PREFIX}_SELECTORS: &[(&str, &str, &str)] = &[')
    for n, name, select in selectors:
        out.append(f'    ("{n}", "{name}", "{select}"),')
    out.append('];')
open(OUT, 'w').write('\n'.join(out) + '\n')
print(f'{len(order)} structs, {len(msgs)} messages -> {OUT}')
