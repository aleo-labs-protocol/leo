/*
seed = 123456789
min_height = 16

[case]
program = "test.aleo"
function = "array_store"
input = ["2u32"]
[case]
program = "test.aleo"
function = "array_store"
input = ["3u32"]
[case]
program = "test.aleo"
function = "struct_store"
input = ["2u32"]
[case]
program = "test.aleo"
function = "struct_store"
input = ["3u32"]
[case]
program = "test.aleo"
function = "nested_array_store"
input = ["true"]
[case]
program = "test.aleo"
function = "nested_array_store"
input = ["false"]
[case]
program = "test.aleo"
function = "nested_if_store"
input = ["true", "true"]
[case]
program = "test.aleo"
function = "nested_if_store"
input = ["true", "false"]
[case]
program = "test.aleo"
function = "nested_if_store"
input = ["false", "true"]
[case]
program = "test.aleo"
function = "mid_branch_read"
input = ["true"]
[case]
program = "test.aleo"
function = "mid_branch_read"
input = ["false"]
[case]
program = "test.aleo"
function = "tuple_else_store"
input = ["true", "5u8"]
[case]
program = "test.aleo"
function = "tuple_else_store"
input = ["false", "5u8"]
*/

struct S {
    m0: i16,
    m1: i16,
}

fn make_pair(x: u8) -> ([u8; 2], u8) {
    return ([x, 7u8], x);
}

program test.aleo {
    fn array_store(x: u32) -> u8 {
        let a: [u8; 2] = [16u8, 13u8];
        if x == 2u32 {
            a = [7u8, 9u8];
            a[1u32] = 0u8;
        }
        return a[1u32];
    }

    fn struct_store(x: u32) -> i16 {
        let a: S = S { m0: 1i16, m1: 2i16 };
        if x == 2u32 {
            a = S { m0: 3i16, m1: 4i16 };
            a.m1 = 9i16;
        }
        return a.m1;
    }

    fn nested_array_store(c: bool) -> u8 {
        let a: [[u8; 2]; 2] = [[1u8, 2u8], [3u8, 4u8]];
        if c {
            a = [[5u8, 6u8], [7u8, 8u8]];
            a[0u32][1u32] = 99u8;
        }
        return a[0u32][1u32];
    }

    fn nested_if_store(c1: bool, c2: bool) -> u8 {
        let a: [u8; 2] = [16u8, 13u8];
        if c1 {
            a = [7u8, 9u8];
            if c2 {
                a[1u32] = 0u8;
            }
        }
        return a[1u32];
    }

    fn mid_branch_read(c: bool) -> [u8; 2] {
        let a: [u8; 2] = [16u8, 13u8];
        let snap: u8 = 0u8;
        if c {
            a = [7u8, 9u8];
            let b: [u8; 2] = a;
            snap = b[1u32];
            a[1u32] = 0u8;
        }
        return [snap, a[1u32]];
    }

    fn tuple_else_store(c: bool, x: u8) -> [u8; 2] {
        let result: [u8; 2] = [0u8, 0u8];
        if c {
            result = [1u8, 2u8];
        } else {
            let (values, replacement) = make_pair(x);
            values[1u32] = replacement;
            result = values;
        }
        return result;
    }

    @noupgrade
    constructor() {}
}
