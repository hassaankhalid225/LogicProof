"""SYNTHETIC SIMATIC SD (`.s7dcl`) project for the ingest scale measurement (lp-sd SD-20).
Not a TIA Portal or SIMATIC AX export; the syntax follows crates/lp-sd/tests/fixtures
(lad_fb.s7dcl, fbd_fc.s7dcl, data.s7dcl, namespace.s7dcl, ob_header_language.s7dcl).

One block per file, in a cycle of four: a FUNCTION_BLOCK with LAD networks (contacts on global
DB members, a coil on its output) and an SCL network that calls the FB four blocks back through
its instance DB; the instance DB of that FB; a FUNCTION with an SCL network (reads and writes
global DB members, one of them spelled in another letter case in every other FC, and calls the
FC four blocks back) and with a UDT-typed temp; and a global DATA_BLOCK typed by members and a
UDT. Every <ns_every>th block (default 16) sits in a NAMESPACE (1: every block). Plus an OB
`Main` that calls every FC.

usage: python3 -I bench/ingest/gen_sd.py <out folder> <blocks> [ns_every]"""
import os, sys

out, blocks = sys.argv[1], int(sys.argv[2])
ns_every = int(sys.argv[3]) if len(sys.argv) > 3 else 16
os.makedirs(out, exist_ok=True)
HEAD = "// SYNTHETIC LogicProof scale fixture (lp-sd SD-20).\n"


def write(name, body):
    with open(os.path.join(out, name), "w") as f:
        f.write(HEAD + body)


def gdb(i):
    """A global DB that exists (D_<4k+3>)."""
    k = (i // 4) * 4 + 3
    return f"D_{k if k < blocks else 3}"


def fb(b):
    ins = "".join(f"        in_{j} : Bool;\n" for j in range(4))
    nets = []
    for n in range(3):
        d = gdb(b - 4 * n) if b >= 4 * n else gdb(3)
        nets.append(
            '    { S7_Language := "LAD" }\n    NETWORK\n        RUNG wire#powerrail\n'
            f'            Contact( #in_{n} )\n            Contact( "{d}".x{n} )\n'
            f'            Coil( #q )\n        END_RUNG\n    END_NETWORK\n')
    if b >= 4:
        nets.append(
            '    { S7_Language := "SCL" }\n    NETWORK\n'
            f'        "G_{b - 4}_DB"(in_0 := #in_1, in_1 := "{gdb(b)}".x1);\n'
            f'        #r := "G_{b - 4}_DB".q;\n    END_NETWORK\n')
    body = (f'{{ S7_Optimized := "TRUE"; S7_PreferredLanguage := "LAD"; S7_Version := "0.1" }}\n'
            f'FUNCTION_BLOCK "G_{b}"\n    VAR_INPUT\n{ins}    END_VAR\n'
            '    VAR_OUTPUT\n        q : Bool;\n        r : Bool;\n    END_VAR\n' + "".join(nets) +
            'END_FUNCTION_BLOCK\n')
    return body


def idb(b):
    return (f'{{ S7_Optimized := "TRUE"; S7_Version := "0.1" }}\nDATA_BLOCK "G_{b}_DB"\n"G_{b}"\n'
            'BEGIN\nEND_DATA_BLOCK\n')


def fc(b):
    d = gdb(b)
    ref = d if b % 8 < 4 else d.lower()
    call = f'        "F_{b - 4}"();\n' if b >= 4 else ""
    return (f'{{ S7_Optimized := "TRUE"; S7_PreferredLanguage := "SCL"; S7_Version := "0.1" }}\n'
            f'FUNCTION "F_{b}" : Void\n    VAR_TEMP\n        t : "U_{(b // 4) * 4 + 3 if (b // 4) * 4 + 3 < blocks else 3}";\n    END_VAR\n'
            '    { S7_Language := "SCL" }\n    NETWORK\n'
            f'        #t.a := "{ref}".x0 AND NOT "{gdb(b + 4)}".x1;\n'
            f'        "{d}".x2 := #t.a;\n{call}    END_NETWORK\nEND_FUNCTION\n')


def gdb_and_udt(b):
    return (f'{{ S7_Optimized := "TRUE"; S7_Version := "0.1" }}\nTYPE "U_{b}"\n    STRUCT\n'
            '        a : Bool;\n        n : Int;\n    END_STRUCT;\nEND_TYPE\n\n'
            f'{{ S7_Optimized := "TRUE"; S7_Version := "0.1" }}\nDATA_BLOCK "D_{b}"\n    VAR\n'
            + "".join(f'        x{j} : Bool;\n' for j in range(4)) +
            f'        u : "U_{b}";\n    END_VAR\nBEGIN\nEND_DATA_BLOCK\n')


for b in range(blocks):
    kind = b % 4
    text = [fb, idb, fc, gdb_and_udt][kind](b - 1 if kind == 1 else b)
    if b % ns_every == 5 % ns_every:
        text = f"NAMESPACE Area{b % 3}\n" + text + "END_NAMESPACE\n"
    write(f"B_{b}.s7dcl", text)

calls = "".join(f'        "F_{b}"();\n' for b in range(2, blocks, 4))
write("Main.s7dcl",
      '{ S7_Optimized := "TRUE" }\nORGANIZATION_BLOCK "Main"\n    { S7_Language := "SCL" }\n'
      f'    NETWORK\n{calls}    END_NETWORK\nEND_ORGANIZATION_BLOCK\n')
