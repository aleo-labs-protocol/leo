/*
seed = 123456789
min_height = 16

[case]
program = "test.aleo"
function = "minimums"
input = ["0i8"]
[case]
program = "test.aleo"
function = "minimums"
input = ["5i8"]
[case]
program = "test.aleo"
function = "positions"
input = ["0i8"]
[case]
program = "test.aleo"
function = "inferred_from_operand"
input = ["-3i8"]
[case]
program = "test.aleo"
function = "inferred_from_operand"
input = ["4i8"]
*/

// A leading `-` on an unsuffixed literal is part of the literal, as it is for
// suffixed ones. So the minimum of a signed type can be written without a
// suffix, and a negative literal takes its type from the other operand.

fn id(v: i8) -> i8 {
    return v;
}

program test.aleo {
    // The minimum of every signed type, typed by the declaration.
    fn minimums(x: i8) -> (i8, i16, i32, i64, i128) {
        let a: i8 = -128;
        let b: i16 = -32768;
        let c: i32 = -2147483648;
        let d: i64 = -9223372036854775808;
        let e: i128 = -170141183460469231731687303715884105728;
        return (a + x, b, c, d, e);
    }

    // Typed by an array element, a call argument, and an operand.
    fn positions(x: i8) -> (i8, i8, i8, i8) {
        let arr: [i8; 2] = [-128, 1];
        let h: i8 = -0x80;
        return (arr[0u32], id(-128), x + -128, h);
    }

    // Typed by the other operand, with and without parentheses.
    fn inferred_from_operand(x: i8) -> (bool, bool, i8) {
        let a = x + (-3);
        return (x == -3, x != (-3), a);
    }

    @noupgrade
    constructor() {}
}
