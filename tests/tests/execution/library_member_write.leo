/*
[case]
program = "test_lib_write.aleo"
function = "eval_root"
input = ["3u8", "7u8"]

[case]
program = "test_lib_write.aleo"
function = "eval_sub"
input = ["4u8", "9u8"]
*/

// --- library: write_lib --- //

export struct Pair {
    a: u8,
    b: [u8; 2],
}

export fn mutate_array_param(x: u8, mut_arr: [u8; 2]) -> u8 {
    mut_arr[0u32] = x + 1u8;
    return mut_arr[0u32] + mut_arr[1u32];
}

export fn mutate_local_and_struct(x: u8, y: u8, p: Pair) -> u8 {
    let arr: [u8; 2] = [x, y];
    arr[1u32] = x + y;
    let mut_p: Pair = p;
    mut_p.a = arr[1u32];
    mut_p.b[0u32] = arr[0u32];
    return mut_p.a + mut_p.b[0u32] + mut_p.b[1u32];
}

// --- Next Module: sub.leo --- //

struct SubPair {
    x: u8,
    y: u8,
}

export fn mutate_in_sub(x: u8, y: u8) -> u8 {
    let arr: [u8; 2] = [x, y];
    arr[0u32] = y;
    let p: SubPair = SubPair { x: x, y: arr[0u32] };
    p.y = arr[0u32] + 1u8;
    return p.x + p.y;
}

// --- Next Program --- //

program test_lib_write.aleo {
    fn eval_root(x: u8, y: u8) -> u8 {
        let r1: u8 = write_lib::mutate_array_param(x, [y, x]);
        let p: write_lib::Pair = write_lib::Pair { a: y, b: [x, y] };
        let r2: u8 = write_lib::mutate_local_and_struct(x, y, p);
        return r1 + r2;
    }

    fn eval_sub(x: u8, y: u8) -> u8 {
        return write_lib::sub::mutate_in_sub(x, y);
    }

    @noupgrade
    constructor() {}
}
