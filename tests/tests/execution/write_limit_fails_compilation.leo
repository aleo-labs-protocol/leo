/*
[case]
program = "test.aleo"
function = "main"
input = ["1u8"]
*/

// Code generation reports more than 32 `set`/`remove` commands in one finalize
// as an error. Compilation must then fail, without producing bytecode.

program test.aleo {
    mapping m: u8 => u8;

    fn main(x: u8) -> Final {
        return final {
            for i: u8 in 0u8..33u8 {
                m.set(i, x);
            }
        };
    }

    @noupgrade
    constructor() {}
}
