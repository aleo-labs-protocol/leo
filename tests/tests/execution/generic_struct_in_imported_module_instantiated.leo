/*
[case]
program = "gm_user.aleo"
function = "main"
input = ["true"]
*/
// A generic struct declared in an imported program's module, instantiated both by
// that program (`Buf::[2]`) and by the importer (`Buf::[3]`). The importer's ABI
// generation skips the template and keeps the specializations (#29701).
program gm_lib.aleo {
    fn first(b: bool) -> bool {
        let buf: shapes::Buf::[2] = shapes::Buf::[2] { bits: [b, false] };
        return buf.bits[0u32];
    }

    @noupgrade
    constructor() {}
}

// --- Next Module: shapes.leo --- //

export struct Buf::[N: u32] {
    bits: [bool; N],
}

// --- Next Program --- //

import gm_lib.aleo;

program gm_user.aleo {
    fn main(b: bool) -> bool {
        let buf: gm_lib.aleo::shapes::Buf::[3] = gm_lib.aleo::shapes::Buf::[3] { bits: [b, false, true] };
        return gm_lib.aleo::first(buf.bits[0u32]);
    }

    @noupgrade
    constructor() {}
}
