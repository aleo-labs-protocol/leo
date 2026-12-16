/*
[case]
program = "unindented_statement.aleo"
function = "main"
input = [ "5u32" ]
*/

program unindented_statement.aleo {
    fn main(a: u32) -> u32 {
        let x = 0u32;
x = a;
        return x;
    }

    @noupgrade
    constructor() {}
}
