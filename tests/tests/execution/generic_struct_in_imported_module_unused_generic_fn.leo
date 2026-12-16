/*
[case]
program = "gu_top.aleo"
function = "main"
input = ["3u8"]
*/
// An imported program's module has a generic struct and an unused generic function
// that builds it. The function is carried through unchanged, so the template must
// stay in the module for it to type-check.
program gu_base.aleo {
    fn id(x: u8) -> u8 {
        return x;
    }

    @noupgrade
    constructor() {}
}

// --- Next Module: shapes.leo --- //

export struct Pair::[N: u32] {
    x: u32,
}

export fn make::[N: u32]() -> u32 {
    let p: Pair::[N] = Pair::[N] { x: N };
    return p.x;
}

// --- Next Program --- //

import gu_base.aleo;

program gu_top.aleo {
    fn main(x: u8) -> u8 {
        return gu_base.aleo::id(x);
    }

    @noupgrade
    constructor() {}
}
