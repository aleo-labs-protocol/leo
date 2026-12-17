/*
[case]
program = "gi_top.aleo"
function = "main"
input = []
*/
// As generic_struct_in_module_nested_generic_calls, but in an imported program.
program gi_base.aleo {
    fn get() -> u32 {
        return shapes::outer::[2u32]();
    }

    @noupgrade
    constructor() {}
}

// --- Next Module: shapes.leo --- //

export struct Pair::[N: u32] {
    x: u32,
}

export fn outer::[M: u32]() -> u32 {
    return inner::[M]();
}

fn inner::[N: u32]() -> u32 {
    let p: Pair::[N] = Pair::[N] { x: N };
    return p.x;
}

// --- Next Program --- //

import gi_base.aleo;

program gi_top.aleo {
    fn main() -> u32 {
        return gi_base.aleo::get();
    }

    @noupgrade
    constructor() {}
}
