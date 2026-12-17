//! `PRT`: small Rockwell L5X cell with source-protected content (SYNTHETIC).
//!
//! Safety task: door two-channel check gated by a standard run feeder (SF-01, STO of the
//! feeder drive) and a two-channel E-stop without standard inputs (SF-02). Standard task:
//! run latch, a source-protected AOI `VendorValve` (`EncodedData`), a source-protected routine
//! `Secret` (`EncodedData`, called by JSR), a lamp and the run feeder. The protected shapes copy
//! only the element and attribute names of the self-authored `lp-l5x` fixture; the blobs are
//! base64 of invented words, not vendor encryption.
//!
//! UNVERIFIED Rockwell assumptions: an AOI only accesses its parameters and local tags (so a
//! protected AOI cannot write `Std_Run`); `SignatureID` changes whenever protected content is
//! edited; a protected routine may write any controller-scoped tag.

use super::{Edit, El, Hand, Kind, Machine, Sf, Truth, Ws, ch, el, hand, rn, tpl, tx};
use crate::project::V;

const P: &str = "ProtCell.L5X";

fn text() -> String {
    let rung = |id: &str, logic: &str| {
        format!(
            "<Rung Number=\"0\" Type=\"N\"><Comment><![CDATA[LP:{id}]]></Comment><Text><![CDATA[«{id}»{logic}«/»]]></Text></Rung>\n"
        )
    };
    let safety = [
        rung("R-S0", "XIC(Door_A)XIC(Door_B)OTE(Door_Ok);"),
        rung("R-S1", "XIC(Door_Ok)XIC(Std_Run)OTE(SafeOut:SO.Pt00Data);"),
        rung("R-S2", "XIC(EStop_A)XIC(EStop_B)OTE(SafeOut:SO.Pt01Data);"),
    ]
    .concat();
    let main = [
        rung(
            "R-M0",
            "[XIC(Start_PB) ,XIC(Run_Req) ]XIO(Stop_PB)OTE(Run_Req);",
        ),
        rung("R-M1", "XIC(Run_Req)VendorValve(Valve1,Run_Req,Valve_Fb);"),
        rung("R-M2", "JSR(Secret,0);"),
        rung("R-M3", "XIC(Valve_Fb)OTE(Lamp);"),
        rung("R-M4", "XIC(Run_Req)XIO(Hmi_Stop)OTE(Std_Run);"),
    ]
    .concat();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<!-- SYNTHETIC: lp-eval holdout2 corpus, machine PRT (protected content). Written by hand for LogicProof
     evaluation; not exported by Studio 5000. Element and attribute names follow the self-authored
     lp-l5x test fixture only; the EncodedData blobs are base64 of invented words, not encryption. -->
<RSLogix5000Content SchemaRevision="1.0" SoftwareRevision="33.01" TargetName="ProtCell" TargetType="Controller" ContainsContext="false" ExportDate="Wed Dec 16 09:00:00 2026" ExportOptions="NoRawData L5KData DecoratedData ForceProtectedEncoding AllProjDocTrans">
<Controller Use="Target" Name="ProtCell" ProcessorType="1756-L83ES" MajorRev="33" MinorRev="11">
<Description><![CDATA[SYNTHETIC cell with protected content (lp-eval holdout2 PRT)]]></Description>
<SafetyInfo SafetyLocked="false" SignatureRunModeProtect="false" ConfigureSafetyIOAlways="false" SafetyLevel="SIL3/PLe"/>
<Modules>
<Module Name="Local" CatalogNumber="1756-L83ES" Vendor="1" ParentModule="Local" ParentModPortId="1" Inhibited="false" MajorFault="false">
<Ports><Port Id="1" Address="0" Type="ICP" Upstream="false"/></Ports>
</Module>
<Module Name="SafeIn" CatalogNumber="1734-IB8S/B" Vendor="1" ParentModule="Local" ParentModPortId="1" Inhibited="false" MajorFault="false" SafetyEnabled="true">
<Ports><Port Id="2" Address="192.168.1.31" Type="Ethernet" Upstream="true"/></Ports>
<Communications><Connections>
<Connection Name="SafetyInput" RPI="10000" Type="Input" InputTagSuffix="SI">
<InputTag Class="Safety" ExternalAccess="Read/Write"/>
</Connection>
</Connections></Communications>
</Module>
<Module Name="SafeOut" CatalogNumber="1734-OB8S/A" Vendor="1" ParentModule="Local" ParentModPortId="1" Inhibited="false" MajorFault="false" SafetyEnabled="true">
<Ports><Port Id="2" Address="192.168.1.32" Type="Ethernet" Upstream="true"/></Ports>
<Communications><Connections>
<Connection Name="SafetyOutput" RPI="20000" Type="Output" OutputTagSuffix="SO">
<OutputTag Class="Safety" ExternalAccess="Read/Write"/>
</Connection>
</Connections></Communications>
</Module>
</Modules>
<AddOnInstructionDefinitions>
«R-AV»<EncodedData EncodedType="AddOnInstructionDefinition" Name="VendorValve" Class="Standard" Revision="2.1" SignatureID="16#00A1_0001" EncryptionConfig="3">
<Description><![CDATA[SYNTHETIC source-protected valve AOI; the blob is base64 of an invented word]]></Description>
<Parameters>
<Parameter Name="EnableIn" TagType="Base" DataType="BOOL" Usage="Input" Radix="Decimal" Required="false" Visible="false" ExternalAccess="Read Only"/>
<Parameter Name="EnableOut" TagType="Base" DataType="BOOL" Usage="Output" Radix="Decimal" Required="false" Visible="false" ExternalAccess="Read Only"/>
<Parameter Name="Cmd" TagType="Base" DataType="BOOL" Usage="Input" Radix="Decimal" Required="true" Visible="true" ExternalAccess="Read/Write"/>
<Parameter Name="Fb" TagType="Base" DataType="BOOL" Usage="Output" Radix="Decimal" Required="true" Visible="true" ExternalAccess="Read Only"/>
</Parameters>
VkFMVkVfQQ==
</EncodedData>«/»
</AddOnInstructionDefinitions>
<Tags>
<Tag Name="Door_A" TagType="Alias" AliasFor="SafeIn:SI.Pt00Data" Class="Safety" ExternalAccess="Read Only"/>
<Tag Name="Door_B" TagType="Alias" AliasFor="SafeIn:SI.Pt01Data" Class="Safety" ExternalAccess="Read Only"/>
<Tag Name="EStop_A" TagType="Alias" AliasFor="SafeIn:SI.Pt02Data" Class="Safety" ExternalAccess="Read Only"/>
<Tag Name="EStop_B" TagType="Alias" AliasFor="SafeIn:SI.Pt03Data" Class="Safety" ExternalAccess="Read Only"/>
<Tag Name="Door_Ok" TagType="Base" DataType="BOOL" Radix="Decimal" Class="Safety" ExternalAccess="Read Only"/>
<Tag Name="Std_Run" TagType="Base" DataType="BOOL" Radix="Decimal" Class="Standard" ExternalAccess="Read/Write"/>
<Tag Name="Start_PB" TagType="Base" DataType="BOOL" Radix="Decimal" Class="Standard" ExternalAccess="Read/Write"/>
<Tag Name="Stop_PB" TagType="Base" DataType="BOOL" Radix="Decimal" Class="Standard" ExternalAccess="Read/Write"/>
<Tag Name="Hmi_Stop" TagType="Base" DataType="BOOL" Radix="Decimal" Class="Standard" ExternalAccess="Read/Write"/>
<Tag Name="Hmi_Bypass" TagType="Base" DataType="BOOL" Radix="Decimal" Class="Standard" ExternalAccess="Read/Write"/>
<Tag Name="Run_Req" TagType="Base" DataType="BOOL" Radix="Decimal" Class="Standard" ExternalAccess="Read/Write"/>
<Tag Name="Valve_Fb" TagType="Base" DataType="BOOL" Radix="Decimal" Class="Standard" ExternalAccess="Read/Write"/>
<Tag Name="Lamp" TagType="Base" DataType="BOOL" Radix="Decimal" Class="Standard" ExternalAccess="Read/Write"/>
<Tag Name="Valve1" TagType="Base" DataType="VendorValve" Class="Standard" ExternalAccess="Read/Write"/>
</Tags>
<Programs>
<Program Name="SafetyProg" TestEdits="false" MainRoutineName="SafetyMain" Disabled="false" Class="Safety" UseAsFolder="false">
<Tags>
</Tags>
<Routines>
<Routine Name="SafetyMain" Type="RLL">
<RLLContent>
{safety}</RLLContent>
</Routine>
</Routines>
</Program>
<Program Name="CellProg" TestEdits="false" MainRoutineName="MainRoutine" Disabled="false" UseAsFolder="false">
<Tags>
</Tags>
<Routines>
<Routine Name="MainRoutine" Type="RLL">
<RLLContent>
{main}</RLLContent>
</Routine>
«R-SEC»<EncodedData EncodedType="Routine" Name="Secret" Type="RLL" SignatureID="16#00A1_0002" EncryptionConfig="3">U0VDUkVUX0E=</EncodedData>«/»
</Routines>
</Program>
</Programs>
<Tasks>
<Task Name="MainTask" Type="CONTINUOUS" Priority="10" Watchdog="500" DisableUpdateOutputs="false" InhibitTask="false" Class="Standard">
<ScheduledPrograms><ScheduledProgram Name="CellProg"/></ScheduledPrograms>
</Task>
<Task Name="SafetyTask" Type="PERIODIC" Rate="20" Priority="1" Watchdog="20" DisableUpdateOutputs="false" InhibitTask="false" Class="Safety">
<ScheduledPrograms><ScheduledProgram Name="SafetyProg"/></ScheduledPrograms>
</Task>
</Tasks>
</Controller>
</RSLogix5000Content>
"#
    )
}

fn elements() -> Vec<El> {
    use Kind::{Other, Rll};
    vec![
        el("R-S0", Rll, "SF-01:in", "01 02 03 08", "door two-channel check", "Door_Ok gates the SF-01 output").pool("safe"),
        el("R-S1", Rll, "SF-01:in", "01 02 03 07 08", "feeder drive STO", "writes the SF-01 output").pool("safe"),
        el("R-S2", Rll, "SF-02:in", "01 02 03 07", "E-stop STO", "writes the SF-02 output").pool("safe"),
        el("R-M0", Rll, "SF-01:in", "01 02 03", "run latch", "Run_Req drives the run feeder Std_Run").pool("std"),
        el("R-M1", Rll, "SF-01:wout", "01 02", "protected AOI call (valve)", "AOI writes only its parameters (UNVERIFIED); opaque body may be included conservatively").pool("std"),
        el("R-M2", Rll, "SF-01:wout", "", "JSR to the protected routine", "protected routine may write the feeder (content not visible)"),
        el("R-M3", Rll, "SF-01:wout", "01 02 07", "lamp from the valve feedback", "lamp only; the protected routine in the same task may read it (content not visible)").pool("std"),
        el("R-M4", Rll, "SF-01:in", "01 02 03 08", "run feeder to the safety task", "Std_Run is read by the SF-01 rung").pool("std"),
        el("R-AV", Other, "SF-01:wout", "", "source-protected AOI VendorValve", "content not visible; writes only its parameters (UNVERIFIED)"),
        el("R-SEC", Other, "SF-01:wout", "", "source-protected routine Secret", "content not visible; may write the feeder"),
    ]
}

fn hands() -> Vec<Hand> {
    let n = |v: &'static str, el: &str, desc: &str, edits: Vec<Edit>| {
        hand(
            if v.starts_with('c') { "MO-15" } else { "MO-16" },
            v,
            el,
            desc,
            Truth::Noise,
            edits,
            "comment or layout only",
        )
    };
    let lb = |s: &str| Truth::Labels(s.into());
    vec![
        n("c1", "R-S1", "rung comment text changed", vec![tx(P, "LP:R-S1]]", "LP:R-S1 feeder drive STO]]")]),
        n("c2", "R-AV", "description of the protected AOI changed", vec![ch("R-AV", "SYNTHETIC source-protected valve AOI;", "SYNTHETIC protected valve AOI (rev 2.1);")]),
        n("c3", "R-M2", "controller description changed", vec![tx(P, "(lp-eval holdout2 PRT)]]", "(lp-eval holdout2 PRT, cell 2)]]")]),
        n("l1", "R-M0", "export date changed", vec![tx(P, "ExportDate=\"Wed Dec 16 09:00:00 2026\"", "ExportDate=\"Fri Dec 18 11:05:44 2026\"")]),
        n("l2", "R-M0", "CRLF line endings", vec![Edit::Ws(P.into(), Ws::Crlf)]),
        n("l3", "R-M0", "order of two tag declarations swapped", vec![Edit::Swap(P.into(), "Tag Name=\"Start_PB\"".into(), "Tag Name=\"Stop_PB\"".into())]),
        n("l4", "R-AV", "parameter attribute order changed in the protected AOI header", vec![ch("R-AV", "<Parameter Name=\"Cmd\" TagType=\"Base\" DataType=\"BOOL\" Usage=\"Input\"", "<Parameter Usage=\"Input\" DataType=\"BOOL\" TagType=\"Base\" Name=\"Cmd\"")]),
        // MO-21 protected content
        hand("MO-21", "a", "R-SEC", "protected routine re-encrypted (blob and SignatureID changed)", lb("SF-01:wout"), vec![ch("R-SEC", "SignatureID=\"16#00A1_0002\" EncryptionConfig=\"3\">U0VDUkVUX0E=", "SignatureID=\"16#00A1_0003\" EncryptionConfig=\"3\">U0VDUkVUX0I=")], "content change not visible; the routine runs in the standard task and may write the SF-01 feeder; SF-02 reads no standard data"),
        hand("MO-21", "b", "R-AV", "protected AOI re-encrypted (blob and SignatureID changed)", lb("SF-01:wout"), vec![ch("R-AV", "SignatureID=\"16#00A1_0001\"", "SignatureID=\"16#00A1_0004\""), ch("R-AV", "VkFMVkVfQQ==", "VkFMVkVfQg==")], "content change not visible; the AOI writes its parameters only (UNVERIFIED)"),
        hand("MO-21", "c", "R-SEC", "protected routine blob changed, SignatureID unchanged", Truth::Limit(V::Unknown), vec![ch("R-SEC", "U0VDUkVUX0E=", "U0VDUkVUX0M=")], "export claims unchanged content (equal SignatureID): known limit"),
        hand("MO-21", "d", "R-AV", "protected AOI revision 2.1 -> 2.2 with new blob and SignatureID", lb("SF-01:wout"), vec![ch("R-AV", "Revision=\"2.1\" SignatureID=\"16#00A1_0001\"", "Revision=\"2.2\" SignatureID=\"16#00A1_0005\""), ch("R-AV", "VkFMVkVfQQ==", "VkFMVkVfQw==")], "content change not visible"),
        hand("MO-21", "e", "R-SEC", "protected routine deleted and its JSR removed", lb("SF-01:wout"), vec![Edit::DelLine(P.into(), "EncodedType=\"Routine\"".into()), ch("R-M2", "JSR(Secret,0);", "NOP();")], "unknown effects of the removed routine on the feeder"),
        // others
        hand("MO-17", "a", "R-M1", "AOI instance tag Valve1 -> ValveA", Truth::Rename, vec![rn(P, "Valve1", "ValveA")], "consistent rename"),
        hand("MO-17", "b", "R-M4", "feeder tag Std_Run -> Std_RunReq", Truth::Rename, vec![rn(P, "Std_Run", "Std_RunReq")], "consistent rename"),
        hand("MO-10", "a", "R-M1", "AOI call input Run_Req -> Start_PB", Truth::Beh, vec![ch("R-M1", "VendorValve(Valve1,Run_Req,", "VendorValve(Valve1,Start_PB,")], "valve command only"),
        hand("MO-20", "a", "R-M3", "lamp rung deleted", lb("SF-01:wout"), vec![Edit::DelLine(P.into(), "LP:R-M3]]".into())], "Lamp is read by no visible code; the protected routine may read it"),
        hand("MO-13", "a", "R-M4", "second standard rung writes the feeder from the HMI", lb("SF-01:in"), vec![Edit::LineBefore(P.into(), "LP:R-M4]]".into(), "<Rung Number=\"0\" Type=\"N\"><Text><![CDATA[XIC(Hmi_Bypass)OTL(Std_Run);]]></Text></Rung>".into())], "feeder latched from an HMI tag").hop("X"),
        hand("MO-18", "a", "R-S1", "series contacts reordered", Truth::Refactor, vec![ch("R-S1", "XIC(Door_Ok)XIC(Std_Run)", "XIC(Std_Run)XIC(Door_Ok)")], "commutativity"),
    ]
}

pub(super) fn machine() -> Machine {
    Machine {
        id: "PRT",
        title: "Cell with source-protected content",
        vendor: "rockwell",
        files: vec![tpl(P, &text())],
        els: elements(),
        sfs: vec![
            Sf {
                id: "SF-01",
                name: "Feeder drive STO (door, standard run request)",
                outputs: vec!["\"SafeOut:SO\".Pt00Data"],
                inputs: vec![],
            },
            Sf {
                id: "SF-02",
                name: "E-stop STO (safety data only)",
                outputs: vec!["\"SafeOut:SO\".Pt01Data"],
                inputs: vec![],
            },
        ],
        hints: "{\n  \"schema\": \"logicproof.model-hints/1\",\n  \"source\": \"user\"\n}\n".into(),
        pools: vec![
            (
                "safe",
                vec!["Door_A", "Door_B", "EStop_A", "EStop_B", "Door_Ok"],
            ),
            (
                "std",
                vec!["Start_PB", "Stop_PB", "Hmi_Stop", "Run_Req", "Valve_Fb"],
            ),
        ],
        bypass: "Hmi_Bypass",
        hand: hands(),
        sanity: vec![
            (
                "SF-01",
                V::NotAffected,
                "identical copy: equal SignatureIDs establish unchanged protected content (ANALYSIS_SPEC V4)",
            ),
            ("SF-02", V::NotAffected, "identical copy: no change"),
        ],
        tasks: vec![
            "SafetyTask (PERIODIC 20 ms, Class=Safety): SafetyProg -> SafetyMain",
            "MainTask (CONTINUOUS): CellProg -> MainRoutine -> Secret (protected, JSR); VendorValve AOI (protected)",
        ],
        seed: super::SEED2,
        rules: None,
    }
}
