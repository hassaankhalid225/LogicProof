(* Synthetic IEC 61131-3 ST fixture. /* not nested */ *)
TYPE
    Color : (Red, Green := 5, Blue) := Red;
    Percent : INT (0..100);
    Level : UINT (Low := 1, High := 2);
    Speed : REAL;
    Pair : STRUCT
        a : INT;
        b : ARRAY [1..2] OF BOOL;
    END_STRUCT;
END_TYPE

VAR_GLOBAL CONSTANT
    MAX_ITEMS : INT := 10;
END_VAR

VAR_GLOBAL
    gStart AT %IX0.0 : BOOL;
    gLamp AT %QX0.1 : BOOL;
    gTimeout : TIME := T#1s500ms;
END_VAR

FUNCTION Square : LREAL
VAR_INPUT
    x : LREAL;
END_VAR
Square := x ** 2;
END_FUNCTION

FUNCTION_BLOCK Blinker
VAR_INPUT
    run : BOOL R_EDGE;
END_VAR
VAR_OUTPUT
    out : BOOL;
END_VAR
VAR
    t : TON := (PT := T#500ms);
    ptr : POINTER TO INT;
    ref : REF_TO INT;
    msg : WSTRING(20) := "hello";
    s : STRING[10] := 'it$'s';
END_VAR
t(IN := run AND NOT t.Q, PT := T#500ms);
IF t.Q THEN
    out := NOT out;
END_IF;
ref^ := 3;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    blink : Blinker;
    c : Color := Color#Green;
    items : ARRAY [0..MAX_ITEMS] OF INT := [3(0), 1, 2];
    p : Pair := (a := 1, b := [TRUE, FALSE]);
    n : INT;
    r : LREAL;
END_VAR
VAR_EXTERNAL
    gStart : BOOL;
END_VAR
blink(run := gStart, out => gLamp);
CASE c OF
    Color#Red: n := 1;
    Color#Green, Color#Blue: n := 2;
END_CASE;
n := (n + 7) MOD 3 * -2;
r := Square(x := INT_TO_LREAL(n)) / 2.5E-1;
gLamp := gLamp OR n <> 0 AND n <= MAX_ITEMS; /* block comment */
END_PROGRAM
