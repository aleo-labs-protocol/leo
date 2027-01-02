/*
[case]
program = "test.aleo"
function = "empty_array_and"
input = ["true"]

[case]
program = "test.aleo"
function = "empty_array_and"
input = ["false"]

[case]
program = "test.aleo"
function = "empty_array_neq"
input = ["true"]

[case]
program = "test.aleo"
function = "unit_and"
input = ["true"]
*/

fn unit() {}

program test.aleo {
    fn main() {}

    view fn empty_array_and(x: bool, a: [u8; 0], b: [u8; 0]) -> (bool, bool) {
        return (x, x && a == b);
    }

    view fn empty_array_neq(x: bool, a: [u8; 0], b: [u8; 0]) -> (bool, bool) {
        return (x, x && a != b);
    }

    view fn unit_and(x: bool) -> (bool, bool) {
        let u = unit();
        let v = unit();
        return (x, x && u == v);
    }

    @noupgrade
    constructor() {}
}
