/*
[case]
program = "gm_top.aleo"
function = "main"
input = ["3u8"]
*/
// An imported program declares a generic struct in a module and never uses it.
// The importer's ABI generation must skip the struct's template (#29701).
program gm_base.aleo {
    fn id(x: u8) -> u8 {
        return x;
    }

    @noupgrade
    constructor() {}
}

// --- Next Module: shapes.leo --- //

export struct Buf::[N: u32] {
    bits: [bool; N],
}

// --- Next Program --- //

import gm_base.aleo;

program gm_top.aleo {
    fn main(x: u8) -> u8 {
        return gm_base.aleo::id(x);
    }

    @noupgrade
    constructor() {}
}
