/*
[case]
program = "test.aleo"
function = "main"
input = ["3u8"]
*/

// A snarkVM closure needs at least one input. So a `@no_inline` function
// without arguments, or with only empty ones, is inlined anyway, with a
// warning that `@no_inline` is ignored.

@no_inline
fn three() -> u8 {
    return 3u8;
}

@no_inline
fn four(empty: [u8; 0]) -> u8 {
    return 4u8;
}

program test.aleo {
    fn main(x: u8) -> u8 {
        let empty: [u8; 0] = [];
        return three() + four(empty) + x;
    }

    @noupgrade
    constructor() {}
}
