/*
[case]
program = "importer.aleo"
function = "main"
input = ["3u8"]
*/

fn unused_arr_param::[N: u32](p: [u8; N]) -> u8 {
    return p[0u32];
}

struct UnusedBuf::[N: u32] {
    bits: [bool; N],
}

program dep_base.aleo {
    fn id(x: u8) -> u8 {
        if false {
            return unused_arr_param::[2u32]([x, x]);
        }
        return x;
    }

    @noupgrade
    constructor() {}
}

// --- Next Program --- //

import dep_base.aleo;

fn unused_arr_loop::[N: u32](xs: [u8; N], a: u8) -> u8 {
    let acc: u8 = a;
    for k: u32 in 0u32..N {
        acc = acc.add_wrapped(xs[k]);
    }
    return acc;
}

fn dead_call_arr_param::[N: u32](p: [u8; N]) -> u8 {
    return p[0u32];
}

program importer.aleo {
    fn main(x: u8) -> u8 {
        let y: u8 = dep_base.aleo::id(x);
        if false {
            let z: u8 = unused_arr_loop::[2u32]([x, y], y);
            return dead_call_arr_param::[2u32]([z, y]);
        }
        return y;
    }

    @noupgrade
    constructor() {}
}
