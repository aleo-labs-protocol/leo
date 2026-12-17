/*
[case]
program = "gn_main.aleo"
function = "main"
input = []
*/
// Specializing `outer::[2]` keeps the original `inner` for a later round, and its
// body still names the `Pair` template, so the template must stay in the module.
program gn_main.aleo {
    fn main() -> u32 {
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
