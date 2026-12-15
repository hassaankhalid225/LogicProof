{attribute 'qualified_only'}
VAR_GLOBAL
    g : INT;
END_VAR
PROGRAM P
VAR
    x : INT; {warning 'check'}
END_VAR
x := g;
END_PROGRAM
