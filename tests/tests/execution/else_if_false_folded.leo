/*
seed = 123456789
min_height = 16

[case]
program = "test.aleo"
function = "a"
input = ["1u8"]
[case]
program = "test.aleo"
function = "a"
input = ["5u8"]
[case]
program = "test.aleo"
function = "b"
input = ["1u8"]
[case]
program = "test.aleo"
function = "b"
input = ["5u8"]
[case]
program = "test.aleo"
function = "nested"
input = ["1u8"]
[case]
program = "test.aleo"
function = "nested"
input = ["4u8"]
[case]
program = "test.aleo"
function = "nested"
input = ["5u8"]
*/

// Constant propagation folds `else if false { .. }` into an empty dummy block.
// As the `otherwise` of a conditional it must be removed, not kept: two such
// blocks under different parents used to panic with "Entered scopes out of order".

program test.aleo {
    // Same shape in two functions.
    fn a(x: u8) -> u8 {
        if x == 1u8 { x = 2u8; } else if false { x = 3u8; }
        return x;
    }

    fn b(x: u8) -> u8 {
        if x == 1u8 { x = 2u8; } else if false { x = 3u8; }
        return x;
    }

    // Same shape twice in one function, once nested in another conditional.
    fn nested(x: u8) -> u8 {
        if x == 1u8 { x = 2u8; } else if false { x = 3u8; }
        if x == 4u8 { if x == 1u8 { x = 2u8; } else if false { x = 3u8; } x = 6u8; }
        return x;
    }

    @noupgrade
    constructor() {}
}
