(* Synthetic fixture (self-authored for lp-st): IEC declaration forms found in the public
   coverage set (COVERAGE.md). *)
TYPE Pair :
STRUCT
    lo : INT;
    hi : INT;
END_STRUCT
END_TYPE

PROGRAM Mixer
VAR
    AT %IX0.3 : BOOL;
    AT %QW2 : WORD := 16#00FF;
    lamp AT %QX1.0 : BOOL;
    limits : ARRAY[1..3] OF Pair := [3(lo := 0, hi := 100)];
END_VAR
    lamp := NOT lamp;
END_PROGRAM
