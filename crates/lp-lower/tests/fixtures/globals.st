(* Synthetic fixture authored for lp-lower tests (not a vendor export). *)
VAR_GLOBAL CONSTANT
    N : INT := 4;
END_VAR
VAR_GLOBAL
    gLevel : ARRAY[1..N] OF REAL := [1.5, 2.5, 2(0.0)];
    gAlarm AT %QX2.3 : BOOL;
    gMode : (Off, Manual, Auto) := Manual;
END_VAR
VAR_GLOBAL RETAIN
    gCount : UDINT;
END_VAR

FUNCTION Avg : REAL
VAR_INPUT
    v : ARRAY[1..N] OF REAL;
END_VAR
VAR
    k : INT;
    s : REAL;
END_VAR
FOR k := 1 TO N DO
    s := s + v[k];
END_FOR;
Avg := s / INT_TO_REAL(N);
END_FUNCTION

PROGRAM Plant
VAR_EXTERNAL
    gLevel : ARRAY[1..N] OF REAL;
    gAlarm : BOOL;
END_VAR
VAR
    mean : REAL;
    p : POINTER TO REAL;
    blink : TOF;
    s : STRING[8] := 'a$'b$N';
    d : TIME := T#-1.5s;
    big : LREAL := 1.0E308;
END_VAR
mean := Avg(v := gLevel);
gAlarm := mean > 3.0 OR gMode = Auto;
gCount := gCount + 1;
p^ := mean;
blink(IN := gAlarm, PT := T#250ms);
IF blink.Q THEN gLevel[2] := -0.0; END_IF;
END_PROGRAM
