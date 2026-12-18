"""SYNTHETIC SimaticML project for the ingest scale measurement (lp-simaticml SM-17).
Not a TIA Portal export; element structure follows crates/lp-simaticml/tests/fixtures
(m2_lad.xml, s01_lad.xml, scl_block.xml, udt.xml, instance_db.xml, tags.xml).

One file per block, in a cycle of four: a LAD FB (global tag contacts, a call of an earlier FB
through its instance DB), the instance DB of the previous FB, an SCL FC (reads and writes global
tags, writes a member of an instance DB, has a UDT-typed temp whose type name is written in
another letter case in every other FC) and a UDT. Plus one tag
table with case-variant pairs (ambiguous names on purpose) and an OB `Main`.

usage: python3 -I bench/ingest/gen_simaticml.py <out folder> <blocks> [tags]"""
import os, sys

out, blocks = sys.argv[1], int(sys.argv[2])
ntags = int(sys.argv[3]) if len(sys.argv) > 3 else 512
os.makedirs(out, exist_ok=True)
IF = "http://www.siemens.com/automation/Openness/SW/Interface/v5"
FLG = "http://www.siemens.com/automation/Openness/SW/NetworkSource/FlgNet/v5"
ST = "http://www.siemens.com/automation/Openness/SW/NetworkSource/StructuredText/v4"
HEAD = '<?xml version="1.0" encoding="utf-8"?>\n<!-- SYNTHETIC LogicProof scale fixture (SM-17). -->\n<Document><Engineering version="V20" />'
TAIL = "</Document>\n"


def tag(i):
    return f"Tag_{i % ntags}"


def write(name, body):
    with open(os.path.join(out, name), "w") as f:
        f.write(HEAD + body + TAIL)


def sections(sec):
    names = ["Input", "Output", "InOut", "Static", "Temp", "Constant"]
    return f'<Sections xmlns="{IF}">' + "".join(
        f'<Section Name="{n}">{sec.get(n, "")}</Section>' for n in names) + "</Sections>"


def member(name, ty):
    return f'<Member Name="{name}" Datatype="{ty}" />'


def lad_fb(b, nets=4, k=4):
    ins = "".join(member(f"in_{n}_{j}", "Bool") for n in range(nets) for j in range(k))
    outs = "".join(member(f"q_{n}", "Bool") for n in range(nets))
    cus = []
    for n in range(nets):
        parts, wires, uid = [], [], 21
        acc = []
        for j in range(k):
            if j % 2:
                parts.append(f'<Access Scope="GlobalVariable" UId="{uid}"><Symbol><Component Name="{tag(b * 7 + n * k + j)}" /></Symbol></Access>')
            else:
                parts.append(f'<Access Scope="LocalVariable" UId="{uid}"><Symbol><Component Name="in_{n}_{j}" /></Symbol></Access>')
            acc.append(uid); uid += 1
        parts.append(f'<Access Scope="LocalVariable" UId="{uid}"><Symbol><Component Name="q_{n}" /></Symbol></Access>')
        q = uid; uid += 1
        con = []
        for j in range(k):
            parts.append(f'<Part Name="Contact" UId="{uid}" />'); con.append(uid); uid += 1
        parts.append(f'<Part Name="Coil" UId="{uid}" />'); coil = uid; uid += 1

        def w(a, c):
            nonlocal uid
            wires.append(f'<Wire UId="{uid}">{a}{c}</Wire>'); uid += 1
        w('<Powerrail />', f'<NameCon UId="{con[0]}" Name="in" />')
        for j in range(k):
            w(f'<IdentCon UId="{acc[j]}" />', f'<NameCon UId="{con[j]}" Name="operand" />')
            nxt = f'<NameCon UId="{con[j+1]}" Name="in" />' if j + 1 < k else f'<NameCon UId="{coil}" Name="in" />'
            w(f'<NameCon UId="{con[j]}" Name="out" />', nxt)
        w(f'<IdentCon UId="{q}" />', f'<NameCon UId="{coil}" Name="operand" />')
        cus.append((parts, wires))
    if b >= 4:
        # Call of the FB four blocks back through its global instance DB.
        c = b - 4
        parts = [f'<Access Scope="GlobalVariable" UId="21"><Symbol><Component Name="{tag(b)}" /></Symbol></Access>',
                 '<Access Scope="LocalVariable" UId="22"><Symbol><Component Name="q_0" /></Symbol></Access>',
                 f'<Call UId="23"><CallInfo Name="G_{c}" BlockType="FB"><Instance Scope="GlobalVariable" UId="24"><Component Name="G_{c}_DB" /></Instance>'
                 '<Parameter Name="in_0_0" Section="Input" Type="Bool" /><Parameter Name="q_0" Section="Output" Type="Bool" /></CallInfo></Call>']
        wires = ['<Wire UId="25"><Powerrail /><NameCon UId="23" Name="en" /></Wire>',
                 '<Wire UId="26"><IdentCon UId="21" /><NameCon UId="23" Name="in_0_0" /></Wire>',
                 '<Wire UId="27"><NameCon UId="23" Name="q_0" /><IdentCon UId="22" /></Wire>']
        cus.append((parts, wires))
    obj = "".join(
        f'<SW.Blocks.CompileUnit ID="{n + 10:X}" CompositionName="CompileUnits"><AttributeList>'
        f'<NetworkSource><FlgNet xmlns="{FLG}"><Parts>{"".join(p)}</Parts><Wires>{"".join(w)}</Wires></FlgNet></NetworkSource>'
        f'<ProgrammingLanguage>LAD</ProgrammingLanguage></AttributeList></SW.Blocks.CompileUnit>'
        for n, (p, w) in enumerate(cus))
    write(f"G_{b}.xml",
          f'<SW.Blocks.FB ID="0"><AttributeList><Interface>{sections({"Input": ins, "Output": outs})}</Interface>'
          f'<MemoryLayout>Optimized</MemoryLayout><Name>G_{b}</Name><Number>{1000 + b}</Number>'
          f'<ProgrammingLanguage>LAD</ProgrammingLanguage></AttributeList><ObjectList>{obj}</ObjectList></SW.Blocks.FB>')


def instance_db(b):
    ins = "".join(member(f"in_{n}_{j}", "Bool") for n in range(4) for j in range(4))
    outs = "".join(member(f"q_{n}", "Bool") for n in range(4))
    write(f"G_{b}_DB.xml",
          f'<SW.Blocks.InstanceDB ID="0"><AttributeList><Interface><Sections xmlns="{IF}">'
          f'<Section Name="Input">{ins}</Section><Section Name="Output">{outs}</Section></Sections></Interface>'
          f'<InstanceOfName>G_{b}</InstanceOfName><InstanceOfType>FB</InstanceOfType><MemoryLayout>Optimized</MemoryLayout>'
          f'<Name>G_{b}_DB</Name><Number>{1000 + b}</Number><ProgrammingLanguage>DB</ProgrammingLanguage></AttributeList></SW.Blocks.InstanceDB>')


class Toks:
    def __init__(self):
        self.uid, self.out = 20, []

    def u(self):
        self.uid += 1
        return self.uid

    def tok(self, t):
        self.out.append(f'<Token Text="{t}" UId="{self.u()}" />')

    def blank(self):
        self.out.append(f'<Blank Num="1" UId="{self.u()}" />')

    def nl(self):
        self.out.append(f'<NewLine Num="1" UId="{self.u()}" />')

    def acc(self, scope, *comps):
        inner = f'<Token Text="." UId="{{}}" />'.join(f'<Component Name="{c}" UId="{{}}" />' for c in comps)
        inner = inner.replace("{}", "%d")
        n = inner.count("%d")
        inner = inner % tuple(self.u() for _ in range(n))
        self.out.append(f'<Access Scope="{scope}" UId="{self.u()}"><Symbol UId="{self.u()}">{inner}</Symbol></Access>')


def scl_fc(b):
    t = Toks()
    db = f"G_{max(b - 1, 0) // 4 * 4}_DB" if b >= 4 else None
    t.nl(); t.acc("LocalVariable", "out"); t.blank(); t.tok(":="); t.blank()
    t.acc("GlobalVariable", tag(b)); t.blank(); t.tok("AND"); t.blank(); t.tok("NOT"); t.blank()
    t.acc("GlobalVariable", tag(b + 1)); t.tok(";"); t.nl()
    t.acc("LocalVariable", "rec", "x"); t.blank(); t.tok(":="); t.blank(); t.acc("LocalVariable", "out"); t.tok(";"); t.nl()
    # A global output (read by later LAD contacts): a register output for impact pairs.
    t.acc("GlobalVariable", tag(b * 3 + 1)); t.blank(); t.tok(":="); t.blank(); t.acc("LocalVariable", "rec", "x"); t.tok(";"); t.nl()
    if db:
        t.acc("GlobalVariable", db, "in_0_0"); t.blank(); t.tok(":="); t.blank(); t.acc("LocalVariable", "rec", "x"); t.tok(";"); t.nl()
    if b % 37 == 2:
        # A name that has two case variants in the tag table: ambiguous, widened.
        t.acc("GlobalVariable", f"tag_{b % ntags}"); t.blank(); t.tok(":="); t.blank(); t.acc("LocalVariable", "out"); t.tok(";"); t.nl()
    udt = f"U_{(b // 4) * 4 + 3}" if (b // 4) * 4 + 3 < blocks else "U_3"
    # Every other FC writes the UDT name in lower case (one folded match).
    udt_ref = udt if b % 8 < 4 else udt.lower()
    temps = member("rec", f"&quot;{udt_ref}&quot;")
    write(f"F_{b}.xml",
          f'<SW.Blocks.FC ID="0"><AttributeList><Interface>{sections({"Output": member("out", "Bool"), "Temp": temps})}</Interface>'
          f'<MemoryLayout>Optimized</MemoryLayout><Name>F_{b}</Name><Number>{1000 + b}</Number>'
          f'<ProgrammingLanguage>SCL</ProgrammingLanguage></AttributeList><ObjectList>'
          f'<SW.Blocks.CompileUnit ID="10" CompositionName="CompileUnits"><AttributeList><NetworkSource>'
          f'<StructuredText xmlns="{ST}">{"".join(t.out)}</StructuredText></NetworkSource>'
          f'<ProgrammingLanguage>SCL</ProgrammingLanguage></AttributeList></SW.Blocks.CompileUnit>'
          f'</ObjectList></SW.Blocks.FC>')


def udt(b):
    write(f"U_{b}.xml",
          f'<SW.Types.PlcStruct ID="0"><AttributeList><Interface><Sections xmlns="{IF}"><Section Name="None">'
          f'{member("x", "Bool")}{member("n", "Int")}</Section></Sections></Interface><Name>U_{b}</Name></AttributeList></SW.Types.PlcStruct>')


for b in range(blocks):
    if b % 4 == 0:
        lad_fb(b)
    elif b % 4 == 1:
        instance_db(b - 1)
    elif b % 4 == 2:
        scl_fc(b)
    else:
        udt(b)

rows = []
for i in range(ntags):
    names = [f"Tag_{i}"] + ([f"TAG_{i}"] if i % 37 == 2 else [])
    for n in names:
        rows.append(f'<SW.Tags.PlcTag ID="{len(rows) + 1}" CompositionName="Tags"><AttributeList><DataTypeName>Bool</DataTypeName>'
                    f'<LogicalAddress>%I{i // 8}.{i % 8}</LogicalAddress><Name>{n}</Name></AttributeList></SW.Tags.PlcTag>')
write("Tags.xml", f'<SW.Tags.PlcTagTable ID="0"><AttributeList><Name>Synthetic IO</Name></AttributeList><ObjectList>{"".join(rows)}</ObjectList></SW.Tags.PlcTagTable>')

calls = "".join(f'<Access Scope="Call" UId="{100 + 10 * i}"><CallInfo Name="F_{b}" BlockType="FC" UId="{101 + 10 * i}"><Token Text="(" UId="{102 + 10 * i}" /><Token Text=")" UId="{103 + 10 * i}" /></CallInfo></Access><Token Text=";" UId="{104 + 10 * i}" /><NewLine Num="1" UId="{105 + 10 * i}" />'
                for i, b in enumerate(range(2, blocks, 4)))
write("Main.xml",
      f'<SW.Blocks.OB ID="0"><AttributeList><Interface>{sections({})}</Interface><MemoryLayout>Optimized</MemoryLayout>'
      f'<Name>Main</Name><Number>1</Number><ProgrammingLanguage>SCL</ProgrammingLanguage></AttributeList><ObjectList>'
      f'<SW.Blocks.CompileUnit ID="10" CompositionName="CompileUnits"><AttributeList><NetworkSource><StructuredText xmlns="{ST}">{calls}</StructuredText></NetworkSource>'
      f'<ProgrammingLanguage>SCL</ProgrammingLanguage></AttributeList></SW.Blocks.CompileUnit></ObjectList></SW.Blocks.OB>')
