"""SYNTHETIC SimaticML LAD function blocks for the drawings scale measurement (ADR-0053).
Not a TIA Portal export; structure follows crates/lp-simaticml/tests/fixtures/m2_lad.xml.
usage: python3 -I bench/drawings/gen_lad.py <out folder> <blocks> <networks per block> <contacts per network>"""
import os, sys

out, blocks, nets, k = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
os.makedirs(out, exist_ok=True)
NS = "http://www.siemens.com/automation/Openness/SW/NetworkSource/FlgNet/v5"
IF = "http://www.siemens.com/automation/Openness/SW/Interface/v5"

def network(n):
    parts, wires, uid = [], [], 21
    acc = []
    for j in range(k):
        parts.append(f'<Access Scope="LocalVariable" UId="{uid}"><Symbol><Component Name="in_{n}_{j}" /></Symbol></Access>')
        acc.append(uid); uid += 1
    parts.append(f'<Access Scope="LocalVariable" UId="{uid}"><Symbol><Component Name="q_{n}" /></Symbol></Access>')
    qacc = uid; uid += 1
    con = []
    for j in range(k):
        parts.append(f'<Part Name="Contact" UId="{uid}" />'); con.append(uid); uid += 1
    parts.append(f'<Part Name="Coil" UId="{uid}" />'); coil = uid; uid += 1
    def w(a, b):
        nonlocal uid
        wires.append(f'<Wire UId="{uid}">{a}{b}</Wire>'); uid += 1
    w('<Powerrail />', f'<NameCon UId="{con[0]}" Name="in" />')
    for j in range(k):
        w(f'<IdentCon UId="{acc[j]}" />', f'<NameCon UId="{con[j]}" Name="operand" />')
        nxt = f'<NameCon UId="{con[j+1]}" Name="in" />' if j + 1 < k else f'<NameCon UId="{coil}" Name="in" />'
        w(f'<NameCon UId="{con[j]}" Name="out" />', nxt)
    w(f'<IdentCon UId="{qacc}" />', f'<NameCon UId="{coil}" Name="operand" />')
    return (f'<SW.Blocks.CompileUnit ID="{n+10:X}" CompositionName="CompileUnits"><AttributeList>'
            f'<NetworkSource><FlgNet xmlns="{NS}"><Parts>{"".join(parts)}</Parts><Wires>{"".join(wires)}</Wires></FlgNet></NetworkSource>'
            f'<ProgrammingLanguage>LAD</ProgrammingLanguage></AttributeList></SW.Blocks.CompileUnit>')

for b in range(blocks):
    ins = "".join(f'<Member Name="in_{n}_{j}" Datatype="Bool" />' for n in range(nets) for j in range(k))
    outs = "".join(f'<Member Name="q_{n}" Datatype="Bool" />' for n in range(nets))
    doc = (f'<?xml version="1.0" encoding="utf-8"?>\n<!-- SYNTHETIC LogicProof scale fixture (ADR-0053). -->\n'
           f'<Document><Engineering version="V20" /><SW.Blocks.FB ID="0"><AttributeList><Interface>'
           f'<Sections xmlns="{IF}"><Section Name="Input">{ins}</Section><Section Name="Output">{outs}</Section>'
           f'<Section Name="InOut" /><Section Name="Static" /><Section Name="Temp" /><Section Name="Constant" /></Sections>'
           f'</Interface><MemoryLayout>Optimized</MemoryLayout><Name>G_{b}</Name><Number>{3000+b}</Number>'
           f'<ProgrammingLanguage>LAD</ProgrammingLanguage></AttributeList><ObjectList>'
           + "".join(network(n) for n in range(nets)) + '</ObjectList></SW.Blocks.FB></Document>\n')
    with open(os.path.join(out, f"G_{b}.xml"), "w") as f:
        f.write(doc)
